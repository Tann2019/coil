//! Everything that depends on a compiler: how to build an app with rustc or Rattle, and how to read their errors.
//!
//! Rattle has two ways to build. `rattle build --unproved` is quick and proves nothing, and is for development. Bazel
//! proves the app and all that it uses.

use crate::app::{App, read, strings};
use crate::finding::Finding;
use crate::json::Json;
use crate::{Done, Failure, template};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Rustc,
    Rattle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Only looks for errors.
    Check,
    Dev,
    Release,
    /// Builds the tests and doesn't run them.
    Tests,
}

/// What a compiler said about one place.
struct Diagnostic {
    is_error: bool,
    finding: Finding,
    /// The compiler's own text.
    rendered: String,
}

struct Outcome {
    /// Where the program is, if the build passed and makes one.
    program: Option<PathBuf>,
    diagnostics: Vec<Diagnostic>,
    /// Why it failed, if no diagnostic says.
    failure: Option<String>,
}

/// The standard library's crates, in the order that Rattle's own README gives them.
const LIBRARY: &[&str] = &["core", "os", "access", "heap", "global", "alloc", "std"];

/// Builds the app's program and says where it is. Prints what the compiler found, with places in templates.
pub fn build(app: &App, backend: Backend, mode: Mode) -> Result<PathBuf, Failure> {
    let outcome = compile(app, backend, mode)?;
    report(&outcome);
    match (outcome.program, outcome.failure) {
        (Some(program), _) => Ok(program),
        (None, Some(failure)) => Err(Failure::Error(failure)),
        (None, None) => Err(Failure::Silent),
    }
}

/// The compiler's errors, and its warnings about the app, as findings. A failure with no place is one at the top of
/// `Cargo.toml`.
pub fn check(app: &App, backend: Backend) -> Result<Vec<Finding>, String> {
    let outcome = compile(app, backend, Mode::Check)?;
    let mut findings: Vec<Finding> = Vec::new();
    for diagnostic in outcome.diagnostics {
        // Each test compiles the app again, as `tests/../src/..`, and so repeats what is wrong with it.
        let is_again = diagnostic.finding.file.starts_with("tests/../") || findings.contains(&diagnostic.finding);
        if !is_again {
            findings.push(diagnostic.finding);
        }
    }
    if let Some(message) = outcome.failure {
        findings.push(Finding {
            file: String::from("Cargo.toml"),
            line: 1,
            column: 1,
            rule: String::from("compiler"),
            message,
            fix: String::new(),
        });
    }
    Ok(findings)
}

/// Runs the app's tests with rustc, since Rattle proves only what is in `src/`.
pub fn test(app: &App, words: &[String]) -> Done {
    let outcome = compile(app, Backend::Rustc, Mode::Tests)?;
    report(&outcome);
    if let Some(failure) = outcome.failure {
        return Err(Failure::Error(failure));
    }
    if outcome.diagnostics.iter().any(|it| it.is_error) {
        return Err(Failure::Silent);
    }
    let mut cargo = cargo(app);
    cargo.args(["test", "--quiet", "--"]).args(words).envs(app.env());
    let status = cargo.status().map_err(|error| format!("can't run cargo: {error}"))?;
    if status.success() { Ok(()) } else { Err(Failure::Silent) }
}

/// Builds the app with Bazel, which checks every proof, and says where the program is.
pub fn prove(app: &App) -> Result<PathBuf, Failure> {
    let (folder, target) = match app.root.strip_prefix(&app.framework) {
        Ok(inside) => (app.framework.clone(), format!("//{}:{}", slashes(inside), app.crate_name())),
        Err(_) => {
            write_bazel_module(app)?;
            (app.root.clone(), format!("//:{}", app.crate_name()))
        }
    };
    let bazel = std::env::var("COIL_BAZEL").unwrap_or_else(|_| String::from("bazel"));
    let status = Command::new(&bazel)
        .args(["build", &target])
        .current_dir(&folder)
        .status()
        .map_err(|error| format!("can't run {bazel}: {error}; install Bazelisk, or set COIL_BAZEL to its path"))?;
    if !status.success() {
        return Err(Failure::Silent);
    }
    let package = app.root.strip_prefix(&app.framework).unwrap_or(Path::new(""));
    Ok(folder.join("bazel-bin").join(package).join(app.crate_name()))
}

/// An app outside the framework is a Bazel module of its own, which has to say where the other two are.
fn write_bazel_module(app: &App) -> Result<(), String> {
    let path = app.root.join("MODULE.bazel");
    if path.exists() {
        return Ok(());
    }
    let module = |name: &str, folder: &Path| {
        let folder = slashes(folder);
        format!(
            "bazel_dep(name = \"{name}\")\nlocal_path_override(\n    module_name = \"{name}\",\n    path = \"{folder}\",\n)\n"
        )
    };
    let text = format!("{}\n{}", module("coil", &app.framework), module("rattle", &rattle_home()?));
    fs::write(&path, text).map_err(|error| format!("can't write {}: {error}", path.display()))
}

fn rattle_home() -> Result<PathBuf, String> {
    match std::env::var_os("RATTLE_HOME") {
        Some(home) => Ok(PathBuf::from(home)),
        None => Err(String::from(
            "set RATTLE_HOME to Rattle's folder, the one with build/rattle and bazel-bin/library in it",
        )),
    }
}

fn compile(app: &App, backend: Backend, mode: Mode) -> Result<Outcome, String> {
    match backend {
        Backend::Rustc => compile_with_cargo(app, mode),
        Backend::Rattle => compile_with_rattle(app, mode),
    }
}

/// Prints errors, and the app's own warnings.
fn report(outcome: &Outcome) {
    for diagnostic in &outcome.diagnostics {
        eprintln!("{}\n", diagnostic.rendered.trim_end());
    }
}

fn cargo(app: &App) -> Command {
    let mut cargo = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cargo.current_dir(&app.root);
    cargo
}

fn compile_with_cargo(app: &App, mode: Mode) -> Result<Outcome, String> {
    let mut cargo = cargo(app);
    match mode {
        Mode::Check => cargo.args(["check", "--all-targets"]),
        Mode::Dev => cargo.arg("build"),
        Mode::Release => cargo.args(["build", "--release"]),
        Mode::Tests => cargo.args(["test", "--no-run"]),
    };
    let output = cargo
        .args(["--quiet", "--message-format=json"])
        .output()
        .map_err(|error| format!("can't run cargo: {error}; install Rust from https://rustup.rs"))?;

    let mut program = None;
    let mut diagnostics = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Some(message) = Json::parse(line) else {
            continue;
        };
        match message.get("reason").text() {
            "compiler-message" => diagnostics.extend(read_cargo_message(app, message.get("message"))),
            "compiler-artifact" if message.get("target").get("name").text() == app.name => {
                let path = message.get("executable").text();
                program = (!path.is_empty()).then(|| PathBuf::from(path)).or(program);
            }
            _ => {}
        }
    }
    Ok(finish(app, &output, program, diagnostics))
}

fn finish(app: &App, output: &Output, program: Option<PathBuf>, mut found: Vec<Diagnostic>) -> Outcome {
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    for mut diagnostic in found.drain(..) {
        map_to_template(app, &mut diagnostic);
        // The same file can be in several crates, as it is with tests.
        if !diagnostics.iter().any(|it| it.finding == diagnostic.finding) {
            diagnostics.push(diagnostic);
        }
    }
    let is_explained = output.status.success() || diagnostics.iter().any(|it| it.is_error);
    let failure = (!is_explained).then(|| {
        let text = String::from_utf8_lossy(&output.stderr);
        let text = text.trim().trim_start_matches("error: ");
        String::from(if text.is_empty() { "the build failed, and the compiler didn't say why" } else { text })
    });
    Outcome { program: program.filter(|_| output.status.success()), diagnostics, failure }
}

/// One of rustc's messages, unless it has no place, or is a warning about the framework.
fn read_cargo_message(app: &App, message: &Json) -> Option<Diagnostic> {
    let is_error = message.get("level").text().starts_with("error");
    let mut span = message.get("spans").list().iter().find(|it| it.get("is_primary") == &Json::Bool(true))?;
    // What a macro wrote has its place in the macro. The app's place is where it was called.
    while !resolve(app, span.get("file_name").text()).1 {
        match span.get("expansion").get("span") {
            Json::Null => break,
            outer => span = outer,
        }
    }
    let (file, is_ours) = resolve(app, span.get("file_name").text());
    if !is_error && !is_ours {
        return None;
    }

    let mut text = String::from(message.get("message").text());
    let label = span.get("label").text();
    if !label.is_empty() {
        text.push_str(&format!(": {label}"));
    }
    let code = message.get("code").get("code").text();
    if !code.is_empty() {
        text.push_str(&format!(" [{code}]"));
    }
    let helps: Vec<&str> = message
        .get("children")
        .list()
        .iter()
        .filter(|it| it.get("level").text() == "help")
        .map(|it| it.get("message").text())
        .collect();
    Some(Diagnostic {
        is_error,
        finding: Finding {
            file,
            line: span.get("line_start").number(),
            column: span.get("column_start").number(),
            rule: String::from("compiler"),
            message: text,
            fix: helps.join("; "),
        },
        rendered: String::from(message.get("rendered").text()),
    })
}

/// A compiler's path as one from the app's folder, and whether it is in there. Cargo gives paths from its workspace,
/// which may be a folder above the app.
fn resolve(app: &App, path: &str) -> (String, bool) {
    for folder in app.root.ancestors() {
        let full = folder.join(path);
        if full.is_file() {
            return match full.strip_prefix(&app.root) {
                Ok(inside) => (slashes(inside), true),
                Err(_) => (slashes(&full), false),
            };
        }
    }
    (String::from(path), false)
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Moves an error in the generated `src/views.rs` to the template that caused it.
fn map_to_template(app: &App, diagnostic: &mut Diagnostic) {
    let finding = &mut diagnostic.finding;
    if finding.file != "src/views.rs" {
        return;
    }
    let Ok(views) = fs::read_to_string(app.root.join("src/views.rs")) else {
        return;
    };
    let Some((file, line)) = template::origin(&views, finding.line) else {
        return;
    };
    let source = fs::read_to_string(app.root.join(&file)).unwrap_or_default();
    let place = (finding.line, finding.column);
    finding.column = find_column(&views, place, source.lines().nth(line - 1).unwrap_or(""));
    finding.file = file;
    finding.line = line;

    let place = format!("{}:{line}:{}", finding.file, finding.column);
    let mut lines: Vec<String> = diagnostic.rendered.lines().map(String::from).collect();
    if let Some(arrow) = lines.iter_mut().find(|it| it.trim_start().starts_with("--> ")) {
        let indent = arrow.len() - arrow.trim_start().len();
        let generated = arrow.trim_start().trim_start_matches("--> ");
        *arrow = format!("{}--> {place} (which became {generated})", " ".repeat(indent));
    }
    diagnostic.rendered = lines.join("\n");
}

/// Looks on the template's line for the name that the compiler pointed at. Gives 1 if it isn't there.
fn find_column(views: &str, (line, column): (usize, usize), target: &str) -> usize {
    let generated = views.lines().nth(line.saturating_sub(1)).unwrap_or("");
    let rest: String = generated.chars().skip(column.saturating_sub(1)).collect();
    let word: String = rest.chars().take_while(|it| crate::lex::is_name(*it)).collect();
    if word.is_empty() {
        return 1;
    }
    for (at, _) in target.match_indices(&word) {
        let is_whole =
            !target[..at].ends_with(crate::lex::is_name) && !target[at + word.len()..].starts_with(crate::lex::is_name);
        if is_whole {
            return target[..at].chars().count() + 1;
        }
    }
    1
}

fn compile_with_rattle(app: &App, mode: Mode) -> Result<Outcome, String> {
    let home = rattle_home()?;
    let output_path = app.private().join("rattle").join(app.crate_name());
    let folder = app.private().join("rattle");
    fs::create_dir_all(&folder).map_err(|error| format!("can't make {}: {error}", folder.display()))?;

    let mut command = Command::new(home.join("build/rattle"));
    command.current_dir(&app.root);
    command.args(["build", "--unproved", "--crate-name", &app.crate_name(), "--output"]).arg(&output_path);
    command.args(["--library-crates", &LIBRARY.join(",")]);
    if mode == Mode::Release {
        command.arg("-O3");
    }
    for name in LIBRARY {
        command.arg(format!("{name}={}", home.join(format!("bazel-bin/library/{name}/{name}.rti")).display()));
    }
    for (name, root, uses) in crates(app)? {
        command.args(["--feature", &format!("{name}/rattle")]);
        let uses: String = uses.iter().map(|it| format!(",{it}")).collect();
        command.arg(format!("{name}={},core,std{uses}", root.display()));
    }
    let output = command
        .output()
        .map_err(|error| format!("can't run {}: {error}; is Rattle built?", home.join("build/rattle").display()))?;

    let diagnostics = read_rattle_messages(app, &String::from_utf8_lossy(&output.stderr));
    // Rattle has no step that only checks.
    Ok(finish(app, &output, Some(output_path), diagnostics))
}

/// Every crate that the app needs, with its root file and the crates it uses, so that each comes after those.
fn crates(app: &App) -> Result<Vec<(String, PathBuf, Vec<String>)>, String> {
    let mut found = Vec::new();
    let uses = dependencies(&read(&app.root.join("Cargo.toml"))?);
    for name in &uses {
        add_crate(app, name, &mut found)?;
    }
    found.push((app.crate_name(), app.root.join("src/main.rs"), uses));
    Ok(found)
}

fn add_crate(app: &App, name: &str, found: &mut Vec<(String, PathBuf, Vec<String>)>) -> Result<(), String> {
    if found.iter().any(|it| it.0 == name) {
        return Ok(());
    }
    let folder = app.framework.join("crates").join(name);
    let uses = dependencies(&read(&folder.join("Cargo.toml"))?);
    for name in &uses {
        add_crate(app, name, found)?;
    }
    let root = ["src/lib.rt", "src/lib.rs"].iter().map(|it| folder.join(it)).find(|it| it.is_file());
    match root {
        Some(root) => {
            found.push((String::from(name), root, uses));
            Ok(())
        }
        None => Err(format!("{} has no src/lib.rs", folder.display())),
    }
}

/// The names under `[dependencies]` that have a `path`.
fn dependencies(manifest: &str) -> Vec<String> {
    let lines = manifest.lines().skip_while(|it| it.trim() != "[dependencies]").skip(1);
    lines
        .take_while(|it| !it.trim_start().starts_with('['))
        .filter_map(|it| it.split_once('='))
        .filter(|(_, value)| !strings(value.trim().trim_start_matches('{'), "path").is_empty())
        .map(|(name, _)| String::from(name.trim()))
        .collect()
}

/// Rattle's errors look like rustc's: `error: ..`, then ` --> file:line:column`, then the code.
fn read_rattle_messages(app: &App, text: &str) -> Vec<Diagnostic> {
    let mut starts: Vec<usize> = text.match_indices("error: ").map(|it| it.0).collect();
    starts.retain(|&at| at == 0 || text[..at].ends_with('\n'));
    let mut diagnostics = Vec::new();
    for (index, &start) in starts.iter().enumerate() {
        let block = &text[start..starts.get(index + 1).copied().unwrap_or(text.len())];
        let Some(place) = block.lines().find_map(|it| it.trim_start().strip_prefix("--> ")) else {
            continue;
        };
        let mut parts = place.rsplitn(3, ':');
        let column = parts.next().and_then(|it| it.trim().parse().ok()).unwrap_or(1);
        let line = parts.next().and_then(|it| it.parse().ok()).unwrap_or(1);
        let message = block.lines().next().unwrap_or("").trim_start_matches("error: ");
        diagnostics.push(Diagnostic {
            is_error: true,
            finding: Finding {
                file: resolve(app, parts.next().unwrap_or("")).0,
                line,
                column,
                rule: String::from("compiler"),
                message: String::from(message),
                fix: String::new(),
            },
            rendered: String::from(block),
        });
    }
    diagnostics
}

#[cfg(test)]
mod tests {
    use super::*;

    fn framework() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").canonicalize().unwrap()
    }

    /// An app that is only in memory, beside the framework's crates.
    fn app() -> App {
        let framework = framework();
        App { root: framework.join("cli"), framework, name: String::from("a-b"), views_use: Vec::new() }
    }

    #[test]
    fn lists_crates_after_what_they_use() {
        let manifest = "[package]\nname = \"a\"\n[dependencies]\ncoil = { path = \"../coil\" }\nother = \"1\"\n[lints]\nb = { path = \"c\" }\n";
        assert_eq!(dependencies(manifest), ["coil"]);

        let mut found = Vec::new();
        add_crate(&app(), "coil", &mut found).unwrap();
        for (index, (name, root, uses)) in found.iter().enumerate() {
            assert!(root.is_file(), "{name}");
            assert!(uses.iter().all(|used| found[..index].iter().any(|it| it.0 == *used)), "{name}");
        }
        assert_eq!(found.last().unwrap().0, "coil");
    }

    #[test]
    fn reads_rattle_errors() {
        let text = "warming up\nerror: no such name\n --> src/main.rs:7:11\n  |\n7 | a\n\nerror: too large\n\
                    error: another\n  --> src/lex.rs:11:9\n";
        let found = read_rattle_messages(&app(), text);
        let found: Vec<String> = found.iter().map(|it| it.finding.to_string()).collect();
        assert_eq!(
            found,
            [
                "error[compiler]: no such name\n  --> src/main.rs:7:11\n",
                "error[compiler]: another\n  --> src/lex.rs:11:9\n",
            ]
        );
    }

    #[test]
    fn finds_the_column_in_a_template() {
        let views = "x\n    out.push_text(&format!(\"{}\", post.titel));";
        assert_eq!(find_column(views, (2, 39), "é <h1 title=\"titel_\">{{ post.titel }}</h1>"), 30);
        assert_eq!(find_column(views, (2, 18), "{{ post.titel }}"), 1);
        assert_eq!(find_column(views, (9, 1), ""), 1);
    }
}
