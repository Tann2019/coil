//! Reads a template into nodes.

use super::{Arg, Branch, Call, Fault, Node, Source, Template, fault};
use crate::lex::{self, Kind};

const DIRECTIVES: &[&str] =
    &["args", "layout", "include", "if", "elseif", "else", "endif", "foreach", "endforeach", "csrf"];

/// What to write in place of Blade's directives that Coil lacks.
const ABSENT: &[(&str, &str)] = &[
    ("extends", "use `@layout('layouts.app', ..)`"),
    ("section", "write the content in place, since all of a template goes in its layout's slot"),
    ("endsection", "remove it, since a layout has one slot"),
    ("yield", "a layout prints its content with `{!! slot !!}`"),
    ("props", "use `@args(name: &Type)`"),
    ("unless", "use `@if (!condition)`"),
    ("endunless", "use `@if (!condition)` and `@endif`"),
    ("forelse", "use `@if (items.is_empty())`, `@else`, `@foreach` and `@endif`"),
    ("for", "use `@foreach (i in 0..10)`"),
    ("endfor", "use `@endforeach`"),
    ("auth", "use `@if (page.is_logged_in())`"),
    ("guest", "use `@if (!page.is_logged_in())`"),
    ("method", "a form can only GET or POST, so give the route its own path"),
    ("php", "move the code to a function, and call it in `{{ }}`"),
    ("raw", "use `{!! html !!}`, where `html` is an `Html`"),
];

pub fn parse(source: &Source) -> Result<Template<'_>, Fault> {
    let function = function_name(&source.name)?;
    let mut parser = Parser { text: &source.text, at: 0, args: None, layout: None, glued: None, in_script: false };
    let (nodes, end) = parser.nodes(0)?;
    if !end.word.is_empty() {
        let opener = if end.word == "endforeach" { "@foreach" } else { "@if" };
        return fault(
            end.at,
            format!("`@{}` has no `{opener}`", end.word),
            format!("remove it, or add the `{opener}`"),
        );
    }
    let (args_at, args) = parser.args.unwrap_or_default();
    Ok(Template { source, function, args_at, args, layout: parser.layout, nodes })
}

/// `posts/show` to `posts_show`.
fn function_name(name: &str) -> Result<String, Fault> {
    for part in name.split('/') {
        let is_plain = part.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_');
        if !is_plain || part.is_empty() || part.starts_with(|c: char| c.is_ascii_digit()) {
            return fault(
                0,
                format!("`{part}` can't be part of a function's name"),
                "name the file with lowercase letters, digits and underscores",
            );
        }
    }
    let function = name.replace('/', "_");
    if lex::is_keyword(&function) {
        return fault(0, format!("`{function}` is a keyword, so no function can have that name"), "rename the file");
    }
    Ok(function)
}

/// What ended a run of nodes: a closing directive, or the end of the file with an empty word.
struct End {
    at: usize,
    word: &'static str,
    /// What an `@elseif` asks.
    condition: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Close {
    Echo,
    Markup,
    Paren,
}

impl Close {
    fn text(self) -> &'static str {
        match self {
            Close::Echo => "}}",
            Close::Markup => "!!}",
            Close::Paren => ")",
        }
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
    args: Option<(usize, Vec<Arg>)>,
    layout: Option<Call>,
    /// The last closing directive that counts as text, since it follows a letter, as in `word@endif`.
    glued: Option<(usize, &'static str)>,
    /// Whether the text so far seems to end inside a `<script>`. It only decides what a broken `{{` means there.
    in_script: bool,
}

/// The text between two nodes. `places` says where in the file each piece of it came from, as the offset in the text
/// and the offset in the file, since directives and comments leave gaps.
#[derive(Default)]
struct Run {
    text: String,
    places: Vec<(usize, usize)>,
}

impl Run {
    fn push(&mut self, at: usize, piece: &str) {
        if piece.is_empty() {
            return;
        }
        let expected = self.places.last().map(|&(offset, from)| from + (self.text.len() - offset));
        if expected != Some(at) {
            self.places.push((self.text.len(), at));
        }
        self.text.push_str(piece);
    }

    fn truncate(&mut self, length: usize) {
        self.text.truncate(length);
        self.places.retain(|it| it.0 < length);
    }
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    /// Reads up to a closing directive or the end. `depth` counts the blocks around these nodes.
    fn nodes(&mut self, depth: usize) -> Result<(Vec<Node>, End), Fault> {
        let mut nodes = Vec::new();
        let mut text = Run::default();
        loop {
            let start = self.at + self.rest().find(['{', '@']).unwrap_or(self.rest().len());
            let piece = &self.text[self.at..start];
            self.note_script(piece);
            text.push(self.at, piece);
            self.at = start;
            let rest = self.rest();
            if rest.is_empty() {
                push_text(&mut nodes, &mut text);
                return Ok((nodes, End { at: start, word: "", condition: None }));
            }
            if rest.starts_with("{{--") {
                let Some(length) = rest.find("--}}") else {
                    return fault(start, "this comment never ends", "end it with `--}}`");
                };
                self.at += length + "--}}".len();
                self.trim_line(start, &mut text);
                continue;
            }
            if rest.starts_with("{{") || rest.starts_with("{!!") {
                match self.echo(start) {
                    Ok(node) => {
                        push_text(&mut nodes, &mut text);
                        nodes.push(node);
                    }
                    // No value can go in a script, so braces that don't hold an expression there are the script's own.
                    Err(_) if self.in_script => {
                        text.push(start, "{");
                        self.at = start + 1;
                    }
                    Err(fault) => return Err(fault),
                }
                continue;
            }
            if rest.starts_with("@@") {
                text.push(start + 1, "@");
                self.at += 2;
                continue;
            }
            let word = rest[1..].split(|c: char| !c.is_ascii_alphanumeric() && c != '_').next().unwrap_or("");
            let is_word = rest.starts_with('@') && word.starts_with(|c: char| c.is_ascii_alphabetic());
            if !is_word || self.follows_a_word(start, word) {
                text.push(start, &rest[..1]);
                self.at += 1;
                continue;
            }

            self.at += 1 + word.len();
            if let Some(word) = closer(word) {
                let condition = match word {
                    "elseif" => Some(self.paren(start, word, "write `@elseif (condition)`")?),
                    _ => None,
                };
                self.trim_line(start, &mut text);
                push_text(&mut nodes, &mut text);
                return Ok((nodes, End { at: start, word, condition }));
            }
            let node = match word {
                "args" => {
                    let is_first = depth == 0 && nodes.is_empty() && text.text.trim().is_empty();
                    self.args(start, is_first)?;
                    self.trim_line(start, &mut text);
                    continue;
                }
                "layout" => {
                    if depth > 0 {
                        return fault(start, "`@layout` is inside a block", "move it to the top of the file");
                    }
                    if self.layout.is_some() {
                        return fault(start, "this is the second `@layout`", "keep one of them");
                    }
                    self.layout = Some(self.call(start, word)?);
                    self.trim_line(start, &mut text);
                    continue;
                }
                "include" => Node::Include(self.call(start, word)?),
                "csrf" => Node::Csrf {
                    at: start,
                    code: self.paren(start, word, "pass the session's token, as in `@csrf(page.csrf)`")?,
                },
                "if" => self.block_if(start, &mut text, depth)?,
                "foreach" => self.block_each(start, &mut text, depth)?,
                _ => Node::Unknown { at: start, word: String::from(word) },
            };
            push_text(&mut nodes, &mut text);
            nodes.push(node);
        }
    }

    /// Follows `<script` and `</script` in a piece of text. It may be wrong, as in a comment, and that is safe: what
    /// it lets through is the template's own text, and every value is still checked where it lands.
    fn note_script(&mut self, piece: &str) {
        let lower = piece.to_ascii_lowercase();
        match (lower.rfind("<script"), lower.rfind("</script")) {
            (Some(open), Some(close)) => self.in_script = open > close,
            (Some(_), None) => self.in_script = true,
            (None, Some(_)) => self.in_script = false,
            (None, None) => {}
        }
    }

    /// Whether an `@` is part of a word, such as an email address.
    fn follows_a_word(&mut self, at: usize, word: &str) -> bool {
        let is_part = self.text[..at].ends_with(|c: char| lex::is_name(c) || c == '.' || c == '-' || c == '+');
        if is_part && let Some(word) = closer(word) {
            self.glued = Some((at, word));
        }
        is_part
    }

    /// When a directive is alone on its line, the line leaves nothing behind. `text` is what came before it.
    fn trim_line(&mut self, start: usize, text: &mut Run) {
        let line = self.text[..start].rfind('\n').map_or(0, |it| it + 1);
        let indent = &self.text[line..start];
        let after = self.rest().trim_start_matches([' ', '\t']);
        if indent.trim().is_empty() && text.text.ends_with(indent) && (after.is_empty() || after.starts_with('\n')) {
            text.truncate(text.text.len() - indent.len());
            self.at = self.text.len() - after.strip_prefix('\n').unwrap_or(after).len();
        }
    }

    fn echo(&mut self, start: usize) -> Result<Node, Fault> {
        let is_markup = self.rest().starts_with("{!!");
        let close = if is_markup { Close::Markup } else { Close::Echo };
        self.at += if is_markup { 3 } else { 2 };
        let code = self.code(start, close)?;
        if code.is_empty() {
            return fault(start, "there is nothing to print here", "write an expression between the braces");
        }
        if is_markup {
            return Ok(Node::Markup { at: start, code });
        }
        Ok(match url_argument(&code) {
            Some(inner) => Node::Echo { at: start, code: inner, is_url: true },
            None => Node::Echo { at: start, code, is_url: false },
        })
    }

    /// `before` is the text before the block, which may end with the directive's indent.
    fn block_if(&mut self, start: usize, before: &mut Run, depth: usize) -> Result<Node, Fault> {
        let mut branches = Vec::new();
        let mut at = start;
        let mut condition = Some(self.paren(start, "if", "write `@if (condition)`")?);
        self.trim_line(start, before);
        loop {
            let (body, end) = self.nodes(depth + 1)?;
            let is_last = condition.is_none();
            branches.push(Branch { at, condition, body });
            match end.word {
                "endif" => return Ok(Node::If { branches }),
                "else" | "elseif" if is_last => {
                    return fault(
                        end.at,
                        format!("`@{}` comes after `@else`", end.word),
                        "put `@else` last, or add the missing `@endif` before this",
                    );
                }
                "else" | "elseif" => condition = end.condition,
                _ => return self.never_closed(start, "if", "endif", &end),
            }
            at = end.at;
        }
    }

    fn block_each(&mut self, start: usize, before: &mut Run, depth: usize) -> Result<Node, Fault> {
        const HINT: &str = "write `@foreach (item in items)`";
        let head = self.paren(start, "foreach", HINT)?;
        if head.starts_with("in ") || head.ends_with(" in") || !has_in(&head) {
            return fault(start, "`@foreach` needs a name and what to go through", HINT);
        }
        self.trim_line(start, before);
        let (body, end) = self.nodes(depth + 1)?;
        if end.word != "endforeach" {
            return self.never_closed(start, "foreach", "endforeach", &end);
        }
        Ok(Node::Each { at: start, head, body })
    }

    fn never_closed<T>(&self, start: usize, word: &str, close: &str, end: &End) -> Result<T, Fault> {
        if let Some((at, glued)) = self.glued
            && glued == close
            && at > start
        {
            let (line, _) = lex::position(self.text, at);
            return fault(
                start,
                format!("this `@{word}` never ends"),
                format!(
                    "the `@{close}` on line {line} counts as text since it follows a letter, so put a space before it"
                ),
            );
        }
        if end.word.is_empty() {
            return fault(start, format!("this `@{word}` never ends"), format!("add `@{close}`"));
        }
        fault(
            end.at,
            format!("expected `@{close}`, and found `@{}`", end.word),
            format!("close the `@{word}` on line {} first", lex::position(self.text, start).0),
        )
    }

    fn args(&mut self, start: usize, is_first: bool) -> Result<(), Fault> {
        const HINT: &str = "write `@args(post: &Post, title: &str)`";
        if self.args.is_some() {
            return fault(start, "this is the second `@args`", "put all of them in the first");
        }
        if !is_first || self.layout.is_some() {
            return fault(start, "`@args` has to come first", "move it to the top of the file");
        }
        let code = self.paren(start, "args", HINT)?;
        let mut args: Vec<Arg> = Vec::new();
        for part in split_at_commas(&code) {
            let Some((name, kind)) = part.split_once(':') else {
                return fault(start, format!("`{}` has no type", part.trim()), HINT);
            };
            let (name, kind) = (name.trim(), kind.trim());
            let is_name = name.chars().all(lex::is_name) && !name.starts_with(|c: char| c.is_ascii_digit());
            if name.is_empty() || kind.is_empty() || !is_name || lex::is_keyword(name) {
                return fault(start, format!("`{}` isn't a name and a type", part.trim()), HINT);
            }
            if name == "out" {
                return fault(
                    start,
                    "the generated code uses the name `out` itself",
                    "call this argument something else",
                );
            }
            if args.iter().any(|it| it.name == name) {
                return fault(start, format!("there are two arguments called `{name}`"), "rename one of them");
            }
            args.push(Arg { name: String::from(name), kind: String::from(kind) });
        }
        self.args = Some((start, args));
        Ok(())
    }

    /// `('layouts.app', page)`, for a `@layout` or an `@include`.
    fn call(&mut self, start: usize, word: &str) -> Result<Call, Fault> {
        let hint = format!("write `@{word}('folder.name', argument)`");
        self.open(start, word, &hint)?;
        let rest = self.rest().trim_start();
        let quote = rest.chars().next().unwrap_or(' ');
        let name = match rest.get(1..).and_then(|it| it.split_once(quote)) {
            Some((name, _)) if quote == '\'' || quote == '"' => name,
            _ => return fault(start, format!("`@{word}` needs the view's name in quotes"), hint),
        };
        self.at = self.text.len() - rest.len() + name.len() + 2;
        let after = self.rest().trim_start();
        if after.starts_with(',') {
            self.at = self.text.len() - after.len() + 1;
        } else if !after.starts_with(')') {
            return fault(start, "expected a comma after the view's name", hint);
        }
        let code = self.code(start, Close::Paren)?;
        let args = String::from(code.trim_end_matches(',').trim_end());
        Ok(Call { at: start, view: name.replace('.', "/"), args })
    }

    fn open(&mut self, start: usize, word: &str, hint: &str) -> Result<(), Fault> {
        let after = self.rest().trim_start_matches([' ', '\t']);
        if !after.starts_with('(') {
            return fault(start, format!("`@{word}` needs parentheses"), hint);
        }
        self.at = self.text.len() - after.len() + 1;
        Ok(())
    }

    /// What is between a directive's parentheses, which can't be nothing.
    fn paren(&mut self, start: usize, word: &str, hint: &str) -> Result<String, Fault> {
        self.open(start, word, hint)?;
        let code = self.code(start, Close::Paren)?;
        if code.is_empty() && word != "args" {
            return fault(start, format!("`@{word}` has nothing in its parentheses"), hint);
        }
        Ok(code)
    }

    /// Reads Rust up to what closes it, and past that. A line break outside a string becomes a space.
    fn code(&mut self, start: usize, close: Close) -> Result<String, Fault> {
        let mut open: Vec<(char, usize)> = Vec::new();
        let mut code = String::new();
        loop {
            let Some(token) = lex::next(self.text, self.at) else {
                let missing = open.last().map_or(close.text(), |it| closing(it.0));
                return fault(start, "this never ends", format!("add the missing `{missing}`"));
            };
            let gap = &self.text[self.at..token.start];
            code.push_str(if gap.contains('\n') { " " } else { gap });
            let text = token.text(self.text);
            if open.is_empty() && self.text[token.start..].starts_with(close.text()) {
                self.at = token.start + close.text().len();
                return Ok(String::from(code.trim()));
            }
            self.at = token.end;
            match token.kind {
                Kind::Broken if text.starts_with('\'') => {
                    return fault(token.start, "this quote has no end", "strings take double quotes, as in Rust");
                }
                Kind::Broken => return fault(token.start, "this string never ends", "add the closing quote"),
                Kind::Comment => {
                    return fault(token.start, "a comment can't go in an expression", "put it in `{{-- --}}` outside");
                }
                Kind::Lifetime if self.rest().starts_with('\'') => {
                    return fault(
                        token.start,
                        "single quotes hold one character",
                        "strings take double quotes, as in Rust",
                    );
                }
                Kind::Punct => match text {
                    "(" | "[" | "{" => open.push((text.chars().next().unwrap_or('('), token.start)),
                    ")" | "]" | "}" => match open.pop() {
                        Some((opener, _)) if closing(opener) == text => {}
                        Some((opener, at)) => {
                            return fault(
                                at,
                                format!("this `{opener}` is closed by a `{text}`"),
                                format!("add the missing `{}`", closing(opener)),
                            );
                        }
                        None => {
                            return fault(
                                token.start,
                                format!("this `{text}` closes nothing"),
                                format!("the expression ends with `{}`", close.text()),
                            );
                        }
                    },
                    "$" => return fault(token.start, "names have no `$` in Rust", "remove the `$`"),
                    ";" if open.is_empty() => {
                        return fault(token.start, "this is a statement, not an expression", "remove the `;`");
                    }
                    _ => {}
                },
                _ => {}
            }
            code.push_str(text);
        }
    }
}

fn closer(word: &str) -> Option<&'static str> {
    ["elseif", "else", "endif", "endforeach"].into_iter().find(|it| *it == word)
}

fn closing(opener: char) -> &'static str {
    match opener {
        '(' => ")",
        '[' => "]",
        _ => "}",
    }
}

fn push_text(nodes: &mut Vec<Node>, run: &mut Run) {
    let run = std::mem::take(run);
    if let Some(&(_, at)) = run.places.first() {
        nodes.push(Node::Text { at, text: run.text, places: run.places });
    }
}

/// `url(x)` gives `x`, but `url(x).len()` and `my_url(x)` give nothing.
fn url_argument(code: &str) -> Option<String> {
    let rest = code.strip_prefix("url")?.trim_start();
    let inner = rest.strip_prefix('(')?;
    let mut depth = 1;
    let mut at = 0;
    while let Some(token) = lex::next(inner, at) {
        at = token.end;
        match token.text(inner) {
            "(" => depth += 1,
            ")" => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return (inner[at..].trim().is_empty() && token.start > 0)
                .then(|| String::from(inner[..token.start].trim()));
        }
    }
    None
}

/// Whether a `foreach` has an `in` outside any brackets.
fn has_in(head: &str) -> bool {
    let mut depth = 0;
    for token in lex::all(head) {
        match token.text(head) {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            "in" if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

/// Splits a list of arguments, where a type may have commas in its brackets.
fn split_at_commas(code: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    let mut before = "";
    for token in lex::all(code) {
        let text = token.text(code);
        match text {
            "(" | "[" | "{" | "<" => depth += 1,
            ">" if before == "-" => {}
            ")" | "]" | "}" | ">" => depth -= 1,
            "," if depth == 0 => {
                parts.push(&code[start..token.start]);
                start = token.end;
            }
            _ => {}
        }
        before = text;
    }
    parts.push(&code[start..]);
    parts.retain(|it| !it.trim().is_empty());
    parts
}

/// What to say of an `@word` that isn't a directive.
pub fn unknown(at: usize, word: &str) -> Fault {
    let advice = ABSENT.iter().find(|it| it.0 == word).map(|it| String::from(it.1));
    let close = crate::closest(word, DIRECTIVES).map(|it| format!("did you mean `@{it}`?"));
    let hint = match advice.or(close) {
        Some(advice) => format!("{advice}; for a literal `@`, write `@@{word}`"),
        None => format!("for a literal `@`, write `@@{word}`"),
    };
    Fault { at, message: format!("there is no directive `@{word}`"), hint }
}
