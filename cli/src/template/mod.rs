//! Compiles `views/**/*.coil.html` to one file of plain functions, `src/views.rs`.
//!
//! [`parse`] reads a template, [`context`] checks that each value lands where escaping is enough, [`links`] checks the
//! templates against each other, and [`emit`] writes the code.

mod context;
mod emit;
mod links;
mod parse;

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

pub const EXTENSION: &str = ".coil.html";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateError {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub message: String,
    pub hint: String,
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error: {}\n  --> {}:{}:{}\n", self.message, self.file, self.line, self.column)?;
        writeln!(f, "  hint: {}", self.hint)
    }
}

/// A problem at a byte of one template. Its file, line and column are added at the end.
#[derive(Debug)]
struct Fault {
    at: usize,
    message: String,
    hint: String,
}

fn fault<T>(at: usize, message: impl Into<String>, hint: impl Into<String>) -> Result<T, Fault> {
    Err(Fault { at, message: message.into(), hint: hint.into() })
}

#[derive(Clone, Debug)]
pub struct Source {
    /// Such as `posts/show`.
    pub name: String,
    /// Such as `views/posts/show.coil.html`.
    pub file: String,
    pub text: String,
}

impl Source {
    pub fn new(name: &str, text: &str) -> Source {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n");
        Source { name: String::from(name), file: format!("views/{name}{EXTENSION}"), text }
    }

    fn report(&self, fault: Fault) -> TemplateError {
        let (line, column) = crate::lex::position(&self.text, fault.at);
        TemplateError { file: self.file.clone(), line, column, message: fault.message, hint: fault.hint }
    }
}

struct Template<'a> {
    source: &'a Source,
    /// Such as `posts_show`.
    function: String,
    /// Where the `@args` is, or the top.
    args_at: usize,
    args: Vec<Arg>,
    layout: Option<Call>,
    nodes: Vec<Node>,
}

#[derive(Debug)]
struct Arg {
    name: String,
    kind: String,
}

/// `'layouts.app', page` in a `@layout` or an `@include`.
#[derive(Debug)]
struct Call {
    at: usize,
    /// Such as `layouts/app`.
    view: String,
    args: String,
}

#[derive(Debug)]
enum Node {
    Text {
        at: usize,
        text: String,
        /// Where the pieces of the text are in the file: the offset in `text`, and the offset in the file.
        places: Vec<(usize, usize)>,
    },
    /// `{{ code }}`, or `{{ url(code) }}`.
    Echo {
        at: usize,
        code: String,
        is_url: bool,
    },
    /// `{!! code !!}`
    Markup {
        at: usize,
        code: String,
    },
    Csrf {
        at: usize,
        code: String,
    },
    Include(Call),
    /// Each branch has its condition, which an `@else` lacks.
    If {
        branches: Vec<Branch>,
    },
    Each {
        at: usize,
        head: String,
        body: Vec<Node>,
    },
    /// `@word` that isn't ours, which only CSS and scripts may have.
    Unknown {
        at: usize,
        word: String,
    },
}

#[derive(Debug)]
struct Branch {
    at: usize,
    condition: Option<String>,
    body: Vec<Node>,
}

/// The whole of `src/views.rs`. `uses` has the paths that the app wants to import there.
pub fn compile(sources: &[Source], uses: &[String]) -> Result<String, Vec<TemplateError>> {
    let mut templates = Vec::new();
    let mut errors = Vec::new();
    for source in sources {
        match parse::parse(source).and_then(|it| context::check(&it).map(|()| it)) {
            Ok(template) => templates.push(template),
            Err(fault) => errors.push(source.report(fault)),
        }
    }
    // With a template missing, calls to it would give misleading errors.
    if errors.is_empty() {
        errors = links::check(&templates);
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(emit::emit(&templates, uses))
}

/// Every template below an app's `views`, in order of its name.
pub fn load(root: &Path) -> io::Result<Vec<Source>> {
    let mut sources = Vec::new();
    load_folder(&root.join("views"), "", &mut sources)?;
    sources.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(sources)
}

fn load_folder(folder: &Path, prefix: &str, sources: &mut Vec<Source>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_dir() {
            load_folder(&entry.path(), &format!("{prefix}{name}/"), sources)?;
        } else if let Some(stem) = name.strip_suffix(EXTENSION) {
            let text = fs::read_to_string(entry.path())
                .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", entry.path().display())))?;
            sources.push(Source::new(&format!("{prefix}{stem}"), &text));
        }
    }
    Ok(())
}

/// The template and the line that a line of `views.rs` came from.
pub fn origin(views: &str, line: usize) -> Option<(String, usize)> {
    let lines: Vec<&str> = views.lines().take(line).collect();
    for line in lines.iter().rev() {
        if let Some((file, number)) = line.trim().strip_prefix("// ").and_then(|it| it.rsplit_once(':')) {
            if file.starts_with("views/") && file.ends_with(EXTENSION) {
                return Some((String::from(file), number.parse().ok()?));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests;
