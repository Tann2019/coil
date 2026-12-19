//! The app that a command works on: its folder, its settings and its generated views.

use crate::finding::Finding;
use crate::{db, lex, template};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

pub struct App {
    pub root: PathBuf,
    pub framework: PathBuf,
    /// The crate's name.
    pub name: String,
    /// What `src/views.rs` imports, besides the framework.
    pub views_use: Vec<String>,
}

impl App {
    /// The app around the current folder.
    pub fn find() -> Result<App, String> {
        let here = std::env::current_dir().map_err(|error| format!("can't tell which folder this is: {error}"))?;
        for folder in here.ancestors() {
            if folder.join("coil.toml").is_file() {
                return App::open(folder);
            }
        }
        Err(String::from("no coil.toml here or above, so this isn't in an app; `coil new NAME` starts one"))
    }

    pub fn open(root: &Path) -> Result<App, String> {
        let settings = read(&root.join("coil.toml"))?;
        let Some(framework) = strings(&settings, "framework").into_iter().next() else {
            return Err(String::from("coil.toml needs `framework = \"..\"`, the folder that has Coil's crates/"));
        };
        let framework = clean(&root.join(framework));
        if !is_framework(&framework) {
            return Err(format!("coil.toml says that Coil is in {}, but there is no crates/coil", framework.display()));
        }
        let manifest = read(&root.join("Cargo.toml"))?;
        let Some(name) = strings(&manifest, "name").into_iter().next() else {
            return Err(String::from("Cargo.toml has no name"));
        };
        Ok(App { root: root.to_path_buf(), framework, name, views_use: strings(&settings, "views_use") })
    }

    /// The name in code, which can't have a dash.
    pub fn crate_name(&self) -> String {
        self.name.replace('-', "_")
    }

    /// A folder for what we keep beside the app, which git ignores.
    pub fn private(&self) -> PathBuf {
        self.root.join(".coil")
    }

    /// Writes `src/views.rs` if it changed, and gives the number of templates.
    pub fn compile_views(&self) -> Result<usize, Vec<Finding>> {
        let output = self.root.join("src/views.rs");
        if !self.root.join("views").is_dir() && !output.exists() {
            return Ok(0);
        }
        let failed = |file: &str, message: String| {
            let fix = String::new();
            vec![Finding { file: String::from(file), line: 1, column: 1, rule: String::from("template"), message, fix }]
        };
        let sources =
            template::load(&self.root).map_err(|error| failed("views", format!("can't read views: {error}")))?;
        let code = template::compile(&sources, &self.views_use)
            .map_err(|errors| errors.into_iter().map(Finding::from).collect::<Vec<Finding>>())?;
        if fs::read_to_string(&output).ok().as_deref() != Some(&code) {
            fs::write(&output, code)
                .map_err(|error| failed("src/views.rs", format!("can't write src/views.rs: {error}")))?;
        }
        Ok(sources.len())
    }

    /// One of our own settings, from the environment or else from `.env`.
    pub fn setting(&self, name: &str) -> Option<String> {
        let given = std::env::var(name).ok();
        given.or_else(|| self.env_file().into_iter().rev().find(|it| it.0 == name).map(|it| it.1))
    }

    fn env_file(&self) -> Vec<(String, String)> {
        parse_env(&fs::read_to_string(self.root.join(".env")).unwrap_or_default())
    }

    /// Settings for the app's process: `.env`, and the local database if nothing names another. What the environment
    /// already has stays.
    pub fn env(&self) -> BTreeMap<String, String> {
        let mut settings: BTreeMap<String, String> = self.env_file().into_iter().collect();
        if !settings.contains_key("COIL_DATABASE_URL")
            && let Some(url) = db::url(self)
        {
            settings.insert(String::from("COIL_DATABASE_URL"), url);
        }
        settings.retain(|name, _| std::env::var_os(name).is_none());
        settings
    }
}

pub fn is_framework(folder: &Path) -> bool {
    folder.join("crates/coil/Cargo.toml").is_file()
}

pub fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("can't read {}: {error}", path.display()))
}

/// Resolves `..` without asking the disk, which keeps the path as the user knows it.
pub fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir if out.file_name().is_some() => {
                out.pop();
            }
            Component::CurDir => {}
            part => out.push(part),
        }
    }
    out
}

/// The strings in the value of a TOML key: one for `a = "b"`, and any number for `a = ["b", "c"]`.
pub fn strings(toml: &str, key: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut lines = toml.lines();
    while let Some(line) = lines.next() {
        let Some(value) = line.trim().strip_prefix(key).and_then(|it| it.trim_start().strip_prefix('=')) else {
            continue;
        };
        let mut value = String::from(value);
        let is_list = value.trim_start().starts_with('[');
        while is_list && !value.contains(']') {
            let Some(line) = lines.next() else { break };
            value.push('\n');
            value.push_str(line);
        }
        for token in lex::all(&value) {
            if token.kind == lex::Kind::Str {
                let text = token.text(&value).trim_matches('"');
                found.push(text.replace("\\\\", "\\").replace("\\\"", "\""));
            }
        }
        return found;
    }
    found
}

/// Lines such as `NAME=value`, where quotes around the value are dropped and `#` starts a comment line.
fn parse_env(text: &str) -> Vec<(String, String)> {
    let mut settings = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        if let Some((name, value)) = line.strip_prefix("export ").unwrap_or(line).split_once('=') {
            let value = value.trim();
            let inner = ['"', '\''].iter().find_map(|&it| value.strip_prefix(it)?.strip_suffix(it));
            settings.push((String::from(name.trim()), String::from(inner.unwrap_or(value))));
        }
    }
    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_settings() {
        let toml = "# views_use = [\"no\"]\nframework = \"../..\"\nviews_use = [\n  \"a::*\",\n  \"b::*\",\n]\n";
        assert_eq!(strings(toml, "framework"), ["../.."]);
        assert_eq!(strings(toml, "views_use"), ["a::*", "b::*"]);
        assert_eq!(strings(toml, "views"), Vec::<String>::new());
        let env = parse_env("# A=1\nB = 2\nexport C='3 = 4'\nD=\"\"\nnothing\n");
        let expected = [("B", "2"), ("C", "3 = 4"), ("D", "")];
        assert_eq!(env, expected.map(|(name, value)| (String::from(name), String::from(value))));
    }

    #[test]
    fn cleans_paths() {
        assert_eq!(clean(Path::new("/a/b/../../c/./d")), Path::new("/c/d"));
    }
}
