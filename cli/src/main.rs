//! The `coil` command: starts apps, writes the usual files, compiles templates, and runs and checks an app.

mod app;
mod backend;
mod check;
mod db;
mod finding;
mod json;
mod lex;
mod lints;
mod make;
mod names;
mod new;
mod serve;
mod template;

use app::App;
use backend::Backend;
use std::process::{Command, ExitCode};

const HELP: &str = "\
Coil, a web framework for Rattle

usage: coil COMMAND [OPTION]...

  new NAME                 start an app in a new folder
  serve                    build and run the app, and again after each change
  check                    look for mistakes in templates and code
  test [NAME]              run the app's tests
  build                    compile the app for release
  views                    compile the templates to src/views.rs

  make:resource NAME       a model, its migration, controller, views and test
  make:model NAME          a model
  make:controller NAME     a controller
  make:view NAME           a template, such as posts.show
  make:migration NAME      an empty SQL file, next in order

  routes                   list the app's routes
  migrate                  run the migrations that haven't run yet
  schema                   list the database's tables and columns
  db:start, db:stop        a local Postgres for development

`coil help COMMAND` has a command's options.
";

/// Each command's usage, and what there is to know about it.
const USAGES: &[(&str, &str)] = &[
    (
        "new",
        "usage: coil new NAME [--framework FOLDER]\n\n\
         Writes a small working app to the folder NAME. The framework is looked for around this folder and around the\n\
         `coil` program, unless --framework or COIL_FRAMEWORK says where it is.\n",
    ),
    (
        "serve",
        "usage: coil serve [--port 8000] [--with rustc|rattle]\n\n\
         Builds the app and runs it on this computer only. It builds again when a file changes, keeps the running app\n\
         if that fails, and starts the app again if it stops. Settings come from the environment, then from `.env`.\n\
         With rattle, RATTLE_HOME has to name Rattle's folder.\n",
    ),
    (
        "check",
        "usage: coil check [--json] [--with rustc|rattle]\n\n\
         Checks the templates, then looks in src/ for code that can panic or skip a protection, then runs the compiler.\n\
         It exits with 1 if it finds anything. With --json it prints a list of\n\
         {\"file\",\"line\",\"column\",\"rule\",\"message\",\"fix\"}.\n\n\
         To keep a line that a rule refuses, say why on the line above: `// coil: allow(index) the array has 4 items`.\n\
         In a template that is `{{-- coil: allow(index) the array has 4 items --}}`.\n\n\
         rules: template, unwrap, expect, panic, unreachable, todo, assert, index, html-raw, no-csrf, allow, compiler\n",
    ),
    (
        "test",
        "usage: coil test [NAME]\n\nCompiles the templates, and runs the tests whose names contain NAME, with rustc.\n",
    ),
    (
        "build",
        "usage: coil build [--prove] [--with rustc|rattle]\n\n\
         Compiles the templates and the app, and prints where the program is. With --prove, Bazel builds it with Rattle\n\
         and checks the proofs, which takes a while. Without it, --with rattle skips all proofs.\n",
    ),
    ("views", "usage: coil views\n\nCompiles views/**/*.coil.html to src/views.rs.\n"),
    (
        "make:resource",
        "usage: coil make:resource NAME\n\n\
         For `Post`, writes a model, a migration, a controller with the seven usual actions, views and a test, and\n\
         prints the routes to add to src/main.rs.\n",
    ),
    ("make:model", "usage: coil make:model NAME\n\nFor `Post`, writes src/models/post.rs, for the table `posts`.\n"),
    ("make:controller", "usage: coil make:controller NAME\n\nFor `posts`, writes src/controllers/posts.rs.\n"),
    ("make:view", "usage: coil make:view NAME\n\nFor `posts.show`, writes views/posts/show.coil.html.\n"),
    (
        "make:migration",
        "usage: coil make:migration NAME\n\n\
         For `add_slug_to_posts`, writes database/migrations/NNNN_add_slug_to_posts.sql. A name such as `create_posts`\n\
         starts with that table.\n",
    ),
    ("routes", "usage: coil routes [--json] [--with rustc|rattle]\n\nBuilds the app and lists its routes.\n"),
    (
        "migrate",
        "usage: coil migrate [--with rustc|rattle]\n\n\
         Runs the files of database/migrations that haven't run yet, in order, in the database COIL_DATABASE_URL.\n\
         Without that setting, it uses the local one of `coil db:start`.\n",
    ),
    ("schema", "usage: coil schema [--json] [--with rustc|rattle]\n\nLists the database's tables and their columns.\n"),
    (
        "db:start",
        "usage: coil db:start\n\n\
         Runs a Postgres for this app on 127.0.0.1:54329, with its data in .coil/pg, and prints its URL. The app's\n\
         commands use it when COIL_DATABASE_URL isn't set. `initdb` and `pg_ctl` come from COIL_PG_BIN or from PATH.\n\
         COIL_PG_DATA puts the data elsewhere, which an app on a Windows drive in WSL needs.\n",
    ),
    ("db:stop", "usage: coil db:stop\n\nStops the Postgres of `coil db:start`, and keeps its data.\n"),
];

/// Why a command failed. A usage error exits with 2, as most programs do.
pub enum Failure {
    Usage(String),
    Error(String),
    /// It has been printed already.
    Silent,
}

impl From<String> for Failure {
    fn from(message: String) -> Failure {
        Failure::Error(message)
    }
}

pub type Done = Result<(), Failure>;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match run(&words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Silent) => ExitCode::from(1),
        Err(Failure::Error(message)) => {
            eprintln!("error: {}", message.trim_end());
            ExitCode::from(1)
        }
        Err(Failure::Usage(message)) => {
            eprintln!("error: {}", message.trim_end());
            ExitCode::from(2)
        }
    }
}

fn run(words: &[String]) -> Done {
    let Some((name, rest)) = words.split_first() else {
        print!("{HELP}");
        return Ok(());
    };
    match name.as_str() {
        "help" | "--help" | "-h" => return help(rest.first()),
        "--version" | "-V" | "version" => {
            println!("coil {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    if rest.iter().any(|it| it == "--help" || it == "-h") {
        return help(Some(name));
    }

    match name.as_str() {
        "new" => {
            let options = Options::read(name, rest, &[], &["--framework"])?;
            new::run(options.only("NAME")?, options.value("--framework"))
        }
        "views" => {
            Options::read(name, rest, &[], &[])?.none()?;
            let app = App::find()?;
            let count = app.compile_views().map_err(|it| finding::fail(&it))?;
            println!("Compiled {count} {} to src/views.rs", if count == 1 { "template" } else { "templates" });
            Ok(())
        }
        "serve" => {
            let options = Options::read(name, rest, &[], &["--port", "--with"])?;
            options.none()?;
            let port = options.value("--port").unwrap_or("8000");
            let port: u16 = port.parse().map_err(|_| Failure::Usage(format!("`{port}` isn't a port")))?;
            serve::run(&App::find()?, port, options.backend()?)
        }
        "build" => {
            let options = Options::read(name, rest, &["--prove"], &["--with"])?;
            options.none()?;
            let app = App::find()?;
            let backend = options.backend()?;
            app.compile_views().map_err(|it| finding::fail(&it))?;
            let program = if options.has("--prove") {
                backend::prove(&app)?
            } else {
                backend::build(&app, backend, backend::Mode::Release)?
            };
            println!("Built {}", program.display());
            Ok(())
        }
        "check" => {
            let options = Options::read(name, rest, &["--json"], &["--with"])?;
            options.none()?;
            check::run(&App::find()?, options.backend()?, options.has("--json"))
        }
        "test" => {
            let options = Options::read(name, rest, &[], &[])?;
            let app = App::find()?;
            app.compile_views().map_err(|it| finding::fail(&it))?;
            backend::test(&app, &options.words)
        }
        "routes" | "schema" | "migrate" => {
            let flags: &[&str] = if name == "migrate" { &[] } else { &["--json"] };
            let options = Options::read(name, rest, flags, &["--with"])?;
            options.none()?;
            run_app(&App::find()?, options.backend()?, name, options.has("--json"))
        }
        "db:start" | "db:stop" => {
            Options::read(name, rest, &[], &[])?.none()?;
            let app = App::find()?;
            if name == "db:start" { db::start(&app) } else { db::stop(&app) }
        }
        "make:controller" | "make:model" | "make:migration" | "make:view" | "make:resource" => {
            let options = Options::read(name, rest, &[], &[])?;
            let given = options.only("NAME")?;
            let app = App::find()?;
            match name.as_str() {
                "make:controller" => make::controller(&app, given),
                "make:model" => make::model(&app, given),
                "make:migration" => make::migration(&app, given),
                "make:view" => make::view(&app, given),
                _ => make::resource(&app, given),
            }
        }
        _ => {
            let names: Vec<&str> = USAGES.iter().map(|it| it.0).collect();
            let hint = match closest(name, &names) {
                Some(close) => format!("did you mean `coil {close}`?"),
                None => String::from("`coil help` lists the commands"),
            };
            Err(Failure::Usage(format!("there is no command `{name}`; {hint}")))
        }
    }
}

fn help(command: Option<&String>) -> Done {
    let Some(name) = command else {
        print!("{HELP}");
        return Ok(());
    };
    match USAGES.iter().find(|it| it.0 == name) {
        Some((_, usage)) => {
            print!("{usage}");
            Ok(())
        }
        None => Err(Failure::Usage(format!("there is no command `{name}`; `coil help` lists them"))),
    }
}

/// Builds the app and runs one of its own commands, which prints the answer.
fn run_app(app: &App, backend: Backend, command: &str, as_json: bool) -> Done {
    app.compile_views().map_err(|it| finding::fail(&it))?;
    let program = backend::build(app, backend, backend::Mode::Dev)?;
    let mut child = Command::new(&program);
    child.arg(command).current_dir(&app.root).envs(app.env());
    if as_json {
        child.arg("--json");
    }
    let status = child.status().map_err(|error| format!("can't run {}: {error}", program.display()))?;
    if status.success() { Ok(()) } else { Err(Failure::Silent) }
}

/// The words after a command: its options, and the rest.
struct Options {
    command: String,
    flags: Vec<String>,
    values: Vec<(String, String)>,
    words: Vec<String>,
}

impl Options {
    fn read(command: &str, words: &[String], flags: &[&str], valued: &[&str]) -> Result<Options, Failure> {
        let mut options =
            Options { command: String::from(command), flags: Vec::new(), values: Vec::new(), words: Vec::new() };
        let mut words = words.iter();
        while let Some(word) = words.next() {
            let (name, given) = match word.split_once('=') {
                Some((name, value)) if name.starts_with("--") => (name, Some(String::from(value))),
                _ => (word.as_str(), None),
            };
            if !word.starts_with('-') {
                options.words.push(word.clone());
            } else if flags.contains(&name) && given.is_none() {
                options.flags.push(word.clone());
            } else if valued.contains(&name) {
                match given.or_else(|| words.next().cloned()) {
                    Some(value) => options.values.push((String::from(name), value)),
                    None => return Err(options.usage(&format!("`{name}` needs a value"))),
                }
            } else {
                return Err(options.usage(&format!("`coil {command}` has no option `{word}`")));
            }
        }
        Ok(options)
    }

    fn usage(&self, message: &str) -> Failure {
        let usage = USAGES.iter().find(|it| it.0 == self.command).and_then(|it| it.1.lines().next()).unwrap_or("");
        Failure::Usage(format!("{message}\n{usage}"))
    }

    fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|it| it == flag)
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.values.iter().rev().find(|it| it.0 == name).map(|it| it.1.as_str())
    }

    fn none(&self) -> Done {
        match self.words.first() {
            Some(word) => Err(self.usage(&format!("`{word}` isn't expected here"))),
            None => Ok(()),
        }
    }

    fn only(&self, what: &str) -> Result<&str, Failure> {
        match self.words.as_slice() {
            [word] => Ok(word),
            [] => Err(self.usage(&format!("{what} is missing"))),
            [_, extra, ..] => Err(self.usage(&format!("`{extra}` isn't expected here"))),
        }
    }

    fn backend(&self) -> Result<Backend, Failure> {
        match self.value("--with") {
            None | Some("rustc") => Ok(Backend::Rustc),
            Some("rattle") => Ok(Backend::Rattle),
            Some(other) => Err(self.usage(&format!("`--with` takes rustc or rattle, not `{other}`"))),
        }
    }
}

/// The option that a misspelled word most likely meant.
pub fn closest<'a>(word: &str, options: &[&'a str]) -> Option<&'a str> {
    let best = options.iter().map(|it| (distance(word, it), *it)).min()?;
    (best.0 <= 1 + word.len() / 5).then_some(best.1)
}

/// How many letters to add, remove, change or swap with the next to get from one word to the other.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut rows: Vec<Vec<usize>> = vec![(0..=b.len()).collect()];
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let change = rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut least = change.min(rows[i - 1][j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                least = least.min(rows[i - 2][j - 2] + 1);
            }
            row.push(least);
        }
        rows.push(row);
    }
    rows[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(words: &[&str]) -> Result<Options, Failure> {
        let words: Vec<String> = words.iter().map(|it| String::from(*it)).collect();
        Options::read("serve", &words, &["--json"], &["--port", "--with"])
    }

    #[test]
    fn reads_options() {
        let options = read(&["--port", "80", "a", "--json", "--with=rattle"]).ok().unwrap();
        assert_eq!(options.value("--port"), Some("80"));
        assert!(options.has("--json"));
        assert!(matches!(options.backend(), Ok(Backend::Rattle)));
        assert!(matches!(options.only("NAME"), Ok("a")));
        for words in [&["--prot", "80"][..], &["--port"], &["--json=1"], &["-x"]] {
            assert!(matches!(read(words), Err(Failure::Usage(_))), "{words:?}");
        }
    }

    #[test]
    fn suggests_only_close_words() {
        assert_eq!(closest("srve", &["serve", "new"]), Some("serve"));
        assert_eq!(closest("endfi", &["endforeach", "endif"]), Some("endif"));
        assert_eq!(closest("banana", &["serve", "new"]), None);
    }

    #[test]
    fn every_command_has_a_usage() {
        for (name, usage) in USAGES {
            assert!(usage.starts_with(&format!("usage: coil {name}")), "{name}");
            assert!(HELP.contains(name), "{name}");
        }
    }
}
