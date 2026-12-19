//! One problem in an app, for a person or as JSON.

use crate::Failure;
use crate::json::quote;
use crate::template::TemplateError;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// From the app's folder, with forward slashes.
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub rule: String,
    pub message: String,
    pub fix: String,
}

impl Finding {
    pub fn to_json(&self) -> String {
        format!(
            "{{\"file\":{},\"line\":{},\"column\":{},\"rule\":{},\"message\":{},\"fix\":{}}}",
            quote(&self.file),
            self.line,
            self.column,
            quote(&self.rule),
            quote(&self.message),
            quote(&self.fix),
        )
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "error[{}]: {}", self.rule, self.message)?;
        writeln!(f, "  --> {}:{}:{}", self.file, self.line, self.column)?;
        if !self.fix.is_empty() {
            writeln!(f, "  fix: {}", self.fix)?;
        }
        Ok(())
    }
}

impl From<TemplateError> for Finding {
    fn from(error: TemplateError) -> Finding {
        Finding {
            file: error.file,
            line: error.line,
            column: error.column,
            rule: String::from("template"),
            message: error.message,
            fix: error.hint,
        }
    }
}

/// Prints each one, for a command that can't go on.
pub fn fail(findings: &[Finding]) -> Failure {
    for finding in findings {
        eprintln!("{finding}");
    }
    Failure::Silent
}

/// A list with one finding on each line.
pub fn list_json(findings: &[Finding]) -> String {
    if findings.is_empty() {
        return String::from("[]");
    }
    let items: Vec<String> = findings.iter().map(Finding::to_json).collect();
    format!("[\n{}\n]", items.join(",\n"))
}
