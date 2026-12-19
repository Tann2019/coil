//! `coil check`: templates, then lints, then the compiler.

use crate::app::{App, read};
use crate::backend::{self, Backend};
use crate::finding::{Finding, list_json};
use crate::{Done, Failure, lints, template};
use std::fs;
use std::path::Path;

pub fn run(app: &App, backend: Backend, as_json: bool) -> Done {
    let findings = find(app, backend)?;
    if as_json {
        println!("{}", list_json(&findings));
    } else {
        for finding in &findings {
            println!("{finding}");
        }
        match findings.len() {
            0 => println!("No problems found"),
            1 => println!("1 problem found"),
            count => println!("{count} problems found"),
        }
    }
    if findings.is_empty() { Ok(()) } else { Err(Failure::Silent) }
}

fn find(app: &App, backend: Backend) -> Result<Vec<Finding>, String> {
    let views = app.compile_views();
    let has_views = views.is_ok();
    let mut findings = views.err().unwrap_or_default();

    let mut files = Vec::new();
    list_code(&app.root.join("src"), "src", &mut files)?;
    for file in &files {
        let source = read(&app.root.join(file))?;
        if file == "src/views.rs" {
            if has_views {
                findings.extend(lint_views(app, &source));
            }
        } else {
            findings.extend(lints::lint(file, &source));
        }
    }
    // With an old views.rs, the compiler would report errors that are only its own.
    if has_views {
        findings.extend(backend::check(app, backend)?);
    }
    Ok(findings)
}

/// The app's `.rs` files, in order.
fn list_code(folder: &Path, name: &str, files: &mut Vec<String>) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("can't read {name}: {error}");
    let mut entries = Vec::new();
    for entry in fs::read_dir(folder).map_err(failed)? {
        let entry = entry.map_err(failed)?;
        entries.push((entry.file_name().to_string_lossy().into_owned(), entry.path()));
    }
    entries.sort();
    for (entry, path) in entries {
        let name = format!("{name}/{entry}");
        if path.is_dir() {
            list_code(&path, &name, files)?;
        } else if name.ends_with(".rs") {
            files.push(name);
        }
    }
    Ok(())
}

/// The expressions in templates can panic too. Their findings and allowances are in the templates.
fn lint_views(app: &App, views: &str) -> Vec<Finding> {
    let mut found: Vec<Finding> = Vec::new();
    for mut finding in lints::lint("src/views.rs", views) {
        if let Some((file, line)) = template::origin(views, finding.line) {
            (finding.file, finding.line, finding.column) = (file, line, 1);
        }
        found.push(finding);
    }
    let mut kept = Vec::new();
    for source in template::load(&app.root).unwrap_or_default() {
        let (here, others) = found.into_iter().partition(|it| it.file == source.file);
        found = others;
        kept.extend(lints::apply_allowances(&source.file, &notes(&source.text), here));
    }
    kept.extend(found);
    kept
}

/// The comments that end on the line where they start.
fn notes(text: &str) -> Vec<(usize, &str)> {
    let mut notes = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if let Some((note, _)) = line.split_once("{{--").and_then(|it| it.1.split_once("--}}")) {
            notes.push((index + 1, note));
        }
    }
    notes
}
