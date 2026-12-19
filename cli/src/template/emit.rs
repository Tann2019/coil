//! Writes the generated Rust. It is plain code that both compilers take: a function for each view, and a call for each
//! piece of it.

use super::{Arg, Call, Node, Template};
use crate::lex;

const HEADER: &str = "\
// Generated from views/ by `coil views`. Don't edit this file: change the template that a comment names instead.

#![allow(unused)]

use coil::prelude::*;
";

pub fn emit(templates: &[Template], uses: &[String]) -> String {
    let mut out = String::from(HEADER);
    for path in uses {
        out.push_str(&format!("use {path};\n"));
    }
    for template in templates {
        let mut writer = Writer { template, out: &mut out, indent: 1 };
        writer.function();
    }
    out
}

struct Writer<'a> {
    template: &'a Template<'a>,
    out: &'a mut String,
    indent: usize,
}

impl Writer<'_> {
    fn function(&mut self) {
        let template = self.template;
        let args: Vec<String> = template.args.iter().map(|it| format!("{}: {}", it.name, it.kind)).collect();
        let head = format!("pub fn {}({}) -> Html {{", template.function, args.join(", "));
        self.out.push('\n');
        self.indent = 0;
        self.statement(template.args_at, &head);
        self.indent = 1;
        self.line("let mut out = Html::new();");
        self.nodes(&template.nodes);
        match &template.layout {
            Some(call) => self.statement(call.at, &called(call, Some("&out"))),
            None => self.line("out"),
        }
        self.out.push_str("}\n");
    }

    fn line(&mut self, code: &str) {
        self.out.push_str(&"    ".repeat(self.indent));
        self.out.push_str(code);
        self.out.push('\n');
    }

    /// One statement, after a comment that says where it came from.
    fn statement(&mut self, at: usize, code: &str) {
        let source = self.template.source;
        self.line(&format!("// {}:{}", source.file, lex::position(&source.text, at).0));
        self.line(code);
    }

    fn nodes(&mut self, nodes: &[Node]) {
        for node in nodes {
            match node {
                Node::Text { at, text, .. } => self.raw(*at, text),
                Node::Unknown { at, word } => self.raw(*at, &format!("@{word}")),
                Node::Echo { at, code, is_url: false } => self.text(*at, code),
                Node::Echo { at, code, is_url: true } => {
                    self.statement(*at, &format!("out.push_text(&coil::safe_url(&{}));", printed(code)));
                }
                Node::Markup { at, code } => {
                    let code =
                        if is_reference(code, &self.template.args) { code.clone() } else { format!("&({code})") };
                    self.statement(*at, &format!("out.push_html({code});"));
                }
                Node::Csrf { at, code } => {
                    self.raw(*at, "<input type=\"hidden\" name=\"_token\" value=\"");
                    self.text(*at, code);
                    self.raw(*at, "\">");
                }
                Node::Include(call) => self.statement(call.at, &format!("out.push_html(&{});", called(call, None))),
                Node::If { branches } => {
                    for (index, branch) in branches.iter().enumerate() {
                        let before = if index == 0 { "" } else { "} else " };
                        let open = match &branch.condition {
                            Some(condition) => format!("{before}if {condition} {{"),
                            None => format!("{before}{{"),
                        };
                        self.statement(branch.at, &open);
                        self.block(&branch.body);
                    }
                    self.line("}");
                }
                Node::Each { at, head, body } => {
                    self.statement(*at, &format!("for {head} {{"));
                    self.block(body);
                    self.line("}");
                }
            }
        }
    }

    fn raw(&mut self, at: usize, text: &str) {
        self.statement(at, &format!("out.push_raw({});", literal(text)));
    }

    fn text(&mut self, at: usize, code: &str) {
        self.statement(at, &format!("out.push_text(&{});", printed(code)));
    }

    fn block(&mut self, nodes: &[Node]) {
        self.indent += 1;
        self.nodes(nodes);
        self.indent -= 1;
    }
}

fn printed(code: &str) -> String {
    format!("format!(\"{{}}\", {code})")
}

/// `layouts_app(page, &out)`, where `last` is the slot.
fn called(call: &Call, last: Option<&str>) -> String {
    let given = Some(call.args.as_str()).filter(|it| !it.is_empty());
    let args: Vec<&str> = given.into_iter().chain(last).collect();
    format!("{}({})", call.view.replace('/', "_"), args.join(", "))
}

/// Whether an expression is already a reference: either `&..`, or an argument whose type is one.
fn is_reference(code: &str, args: &[Arg]) -> bool {
    code.starts_with('&') || args.iter().any(|it| it.name == code && it.kind.starts_with('&'))
}

/// A string literal on one line.
fn literal(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || is_invisible(c) => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Characters that a reader can't see. Compilers refuse some of them in a literal, since they reorder text.
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}
