//! Follows the HTML around each value, and refuses a value where escaping `& < > " '` wouldn't keep it harmless.
//!
//! It knows as much of HTML's syntax as that takes. Each template starts and ends in plain text, and the branches of an
//! `@if` have to leave off in the same place, so a template can be checked alone.

use super::{Fault, Node, Template, fault, parse};

#[derive(Clone, Debug, PartialEq)]
enum State {
    Text,
    /// Just after a `<`.
    Open,
    /// `<!doctype`, up to the `>`.
    Declaration,
    /// Inside `<!-- -->`, with how many dashes were just read.
    Comment(usize),
    /// In a tag's name.
    Tag(Tag),
    /// In a tag, between attributes.
    Space(Tag),
    /// In an attribute's name.
    Name(Tag, String),
    /// After an attribute's name, where an `=` may follow.
    Named(Tag, String),
    Equals(Tag, String),
    Quoted(Tag, char, Value),
    Unquoted(Tag, String),
    /// In one of `RAW_TAGS`. The second field is what may be the start of its closing tag.
    Raw(Tag, String),
}

/// The name of a tag, with a `/` first if it closes one.
type Tag = String;

#[derive(Clone, Debug, PartialEq)]
struct Value {
    attribute: String,
    start: Start,
}

/// What an attribute's value has so far, if it is a URL.
#[derive(Clone, Debug, PartialEq)]
enum Start {
    /// This much, which could still become `javascript:`.
    Undecided(String),
    Harmless,
    /// It is `javascript:` or the like.
    Code,
}

const RAW_TAGS: &[&str] = &["script", "style", "textarea", "title"];
const URL_ATTRIBUTES: &[&str] = &["href", "src", "action", "formaction", "xlink:href", "data", "poster"];
const CODE_SCHEMES: &[&str] = &["javascript:", "vbscript:", "data:"];

pub fn check(template: &Template) -> Result<(), Fault> {
    let end = walk(&template.nodes, State::Text)?;
    if end == State::Text || end == State::Open {
        return Ok(());
    }
    fault(
        template.source.text.len(),
        format!("the template ends {}", place(&end)),
        "close it in this file, since a layout and an include can't see into it",
    )
}

fn walk(nodes: &[Node], mut state: State) -> Result<State, Fault> {
    for node in nodes {
        state = match node {
            Node::Text { text, .. } => read(text, state),
            Node::Echo { at, is_url, .. } => {
                check_echo(*at, *is_url, &state)?;
                // After a checked URL, which may be empty, what follows could still be the start.
                if let State::Comment(_) = state { State::Comment(0) } else { state }
            }
            Node::Markup { at, .. } => {
                needs_text(*at, &state, "`{!! !!}` prints whole HTML", "use `{{ }}`, which escapes")?;
                state
            }
            Node::Csrf { at, .. } => {
                needs_text(*at, &state, "`@csrf` prints an `<input>`", "put it inside the `<form>`, outside any tag")?;
                state
            }
            Node::Include(call) => {
                needs_text(call.at, &state, "`@include` prints whole HTML", "move it outside the tag")?;
                state
            }
            Node::If { branches } => {
                let mut end: Option<State> = None;
                let mut has_else = false;
                for branch in branches {
                    let here = walk(&branch.body, state.clone())?;
                    has_else = branch.condition.is_none();
                    end = Some(match end {
                        None => here,
                        Some(before) => merge(branch.at, "the branches of this `@if` end", before, here)?,
                    });
                }
                match end {
                    None => state,
                    Some(end) if has_else => end,
                    Some(end) => merge(branches[0].at, "this `@if` starts and ends", state, end)?,
                }
            }
            Node::Each { at, body, .. } => {
                let end = walk(body, state.clone())?;
                merge(*at, "this `@foreach` starts and ends", state, end)?
            }
            Node::Unknown { at, word } => match &state {
                State::Raw(tag, _) if tag == "style" || tag == "script" => read(&format!("@{word}"), state),
                _ => return Err(parse::unknown(*at, word)),
            },
        };
    }
    Ok(state)
}

/// The state after either of two ways through. They may differ only in how much of an attribute is written.
fn merge(at: usize, what: &str, a: State, b: State) -> Result<State, Fault> {
    if a == b {
        return Ok(a);
    }
    match (&a, &b) {
        (State::Text | State::Open, State::Text | State::Open) => return Ok(State::Open),
        (State::Space(x), State::Named(y, _)) if x == y => return Ok(b),
        (State::Named(x, _), State::Space(y)) if x == y => return Ok(a),
        (State::Quoted(x, p, v), State::Quoted(y, q, w)) if x == y && p == q && v.attribute == w.attribute => {
            return Ok(if danger(&v.start) >= danger(&w.start) { a } else { b });
        }
        (State::Raw(x, _), State::Raw(y, _)) if x == y => return Ok(a),
        (State::Comment(x), State::Comment(y)) => return Ok(if x > y { a } else { b }),
        _ => {}
    }
    fault(
        at,
        format!("{what} in different places: {}, and {}", place(&a), place(&b)),
        "close each tag and quote in the block that opens it",
    )
}

fn danger(start: &Start) -> usize {
    match start {
        Start::Harmless => 0,
        Start::Undecided(text) => 1 + text.len(),
        Start::Code => usize::MAX,
    }
}

fn needs_text(at: usize, state: &State, what: &str, hint: &str) -> Result<(), Fault> {
    if *state == State::Text {
        return Ok(());
    }
    fault(at, format!("{what}, so it can't go {}", place(state)), hint)
}

/// Where a state is, for a message.
fn place(state: &State) -> String {
    match state {
        State::Text => String::from("in plain text"),
        State::Open => String::from("right after a `<`"),
        State::Declaration => String::from("in a `<!` declaration"),
        State::Comment(_) => String::from("in a `<!-- -->` comment"),
        State::Tag(_) => String::from("in a tag's name"),
        State::Space(tag) | State::Name(tag, _) | State::Named(tag, _) => format!("inside a `<{tag}>` tag"),
        State::Equals(_, name) | State::Unquoted(_, name) => format!("in the unquoted value of `{name}`"),
        State::Quoted(_, _, value) => format!("in the value of `{}`", value.attribute),
        State::Raw(tag, _) => format!("inside `<{tag}>`"),
    }
}

fn check_echo(at: usize, is_url: bool, state: &State) -> Result<(), Fault> {
    let refuse = |why: &str, hint: &str| fault(at, format!("`{{{{ }}}}` can't go {}: {why}", place(state)), hint);
    match state {
        State::Text | State::Comment(_) => Ok(()),
        State::Open | State::Tag(_) => {
            refuse("the value could name any tag, such as `script`", "write the tag out, or a space after the `<`")
        }
        State::Declaration => refuse("a value has no meaning there", "write the declaration out"),
        State::Raw(tag, _) if tag == "script" => refuse(
            "a script doesn't decode HTML escapes, and the value could end a string or run as code",
            "put the value in a quoted `data-` attribute, and read that from the script",
        ),
        State::Raw(tag, _) if tag == "style" => refuse(
            "CSS doesn't decode HTML escapes, and the value could add rules of its own",
            "choose between classes with `@if`",
        ),
        State::Raw(..) => Ok(()),
        State::Space(_) | State::Name(..) | State::Named(..) => refuse(
            "the value could add any attribute, such as `onclick`",
            "write the attribute out, as in `title=\"{{ value }}\"`, or use `@if` for one like `checked`",
        ),
        State::Equals(_, name) | State::Unquoted(_, name) => refuse(
            "a space in the value would start another attribute",
            &format!("add quotes, as in `{name}=\"{{{{ value }}}}\"`"),
        ),
        State::Quoted(_, _, value) => {
            if let Some((why, hint)) = refused_attribute(&value.attribute) {
                return refuse(why, hint);
            }
            match &value.start {
                Start::Code => {
                    refuse("the browser runs this URL as code", "use a plain URL, and a script with an event listener")
                }
                Start::Undecided(_) if !is_url => refuse(
                    "at the start of a URL, the value could be `javascript:`, which runs as code",
                    "wrap it, as in `{{ url(value) }}`, or write the start of the path before it",
                ),
                _ => Ok(()),
            }
        }
    }
}

/// Why no value can go in an attribute, and what to do about it.
fn refused_attribute(name: &str) -> Option<(&'static str, &'static str)> {
    let runs_code = name.starts_with("on")
        || name.starts_with("hx-on")
        || name.starts_with("x-")
        || name.starts_with("v-")
        || name.starts_with([':', '@']);
    if runs_code {
        return Some((
            "the browser decodes the escapes, and then the attribute runs as code",
            "put the value in a `data-` attribute, and read that from a script",
        ));
    }
    match name {
        "style" => Some((
            "the browser decodes the escapes, and the value could add CSS of its own",
            "choose between classes with `@if`, or put the value in a `data-` attribute",
        )),
        "srcdoc" => Some((
            "the browser decodes the escapes, and then reads the value as a whole page",
            "use `src`, with a route that renders the page",
        )),
        _ => None,
    }
}

fn read(text: &str, mut state: State) -> State {
    for c in text.chars() {
        state = step(state, c);
    }
    state
}

fn step(state: State, c: char) -> State {
    match state {
        State::Text if c == '<' => State::Open,
        State::Text => State::Text,
        State::Open => match c {
            '<' => State::Open,
            '!' => State::Declaration,
            '/' => State::Tag(String::from("/")),
            c if c.is_ascii_alphabetic() => State::Tag(String::from(c.to_ascii_lowercase())),
            _ => State::Text,
        },
        // A browser ends `<!-->` and `<!--->` right there, so the first dashes count.
        State::Declaration if c == '-' => State::Comment(1),
        State::Declaration if c == '>' => State::Text,
        State::Declaration => State::Declaration,
        State::Comment(dashes) => match c {
            '-' => State::Comment(dashes + 1),
            '>' if dashes >= 2 => State::Text,
            // It takes `--!>` as an end too.
            '!' if dashes >= 2 => State::Comment(dashes),
            _ => State::Comment(0),
        },
        State::Tag(mut tag) => {
            if c == '>' {
                after_tag(tag)
            } else if c.is_whitespace() || c == '/' {
                State::Space(tag)
            } else {
                tag.push(c.to_ascii_lowercase());
                State::Tag(tag)
            }
        }
        State::Space(tag) => in_tag(tag, c),
        State::Name(tag, mut name) => match c {
            '=' => State::Equals(tag, name),
            '/' => State::Space(tag),
            '>' => after_tag(tag),
            c if c.is_whitespace() => State::Named(tag, name),
            c => {
                name.push(c.to_ascii_lowercase());
                State::Name(tag, name)
            }
        },
        State::Named(tag, name) => match c {
            '=' => State::Equals(tag, name),
            c if c.is_whitespace() => State::Named(tag, name),
            c => in_tag(tag, c),
        },
        State::Equals(tag, name) => match c {
            '"' | '\'' => {
                let is_url = URL_ATTRIBUTES.contains(&name.as_str());
                let start = if is_url { Start::Undecided(String::new()) } else { Start::Harmless };
                State::Quoted(tag, c, Value { attribute: name, start })
            }
            '>' => after_tag(tag),
            c if c.is_whitespace() => State::Equals(tag, name),
            _ => State::Unquoted(tag, name),
        },
        State::Quoted(tag, quote, _) if c == quote => State::Space(tag),
        State::Quoted(tag, quote, value) => {
            let start = after_start(value.start, c);
            State::Quoted(tag, quote, Value { attribute: value.attribute, start })
        }
        State::Unquoted(tag, name) => match c {
            '>' => after_tag(tag),
            c if c.is_whitespace() => State::Space(tag),
            _ => State::Unquoted(tag, name),
        },
        State::Raw(tag, seen) => in_raw(tag, seen, c),
    }
}

fn in_tag(tag: Tag, c: char) -> State {
    match c {
        '>' => after_tag(tag),
        '/' => State::Space(tag),
        c if c.is_whitespace() => State::Space(tag),
        c => State::Name(tag, String::from(c.to_ascii_lowercase())),
    }
}

fn after_tag(tag: Tag) -> State {
    if RAW_TAGS.contains(&tag.as_str()) { State::Raw(tag, String::new()) } else { State::Text }
}

/// Looks for `</script` and the like. `seen` is as much of it as was just read.
fn in_raw(tag: Tag, mut seen: String, c: char) -> State {
    let close = format!("</{tag}");
    if seen == close {
        if c == '>' {
            return State::Text;
        }
        if c.is_whitespace() || c == '/' {
            return State::Space(format!("/{tag}"));
        }
    }
    seen.push(c.to_ascii_lowercase());
    if !close.starts_with(&seen) {
        seen = String::from(if c == '<' { "<" } else { "" });
    }
    State::Raw(tag, seen)
}

fn after_start(start: Start, c: char) -> Start {
    let Start::Undecided(mut text) = start else {
        return start;
    };
    // Browsers skip these before a scheme, and some of them inside it.
    if c.is_whitespace() || c.is_control() {
        return Start::Undecided(text);
    }
    text.push(c.to_ascii_lowercase());
    if CODE_SCHEMES.contains(&text.as_str()) {
        Start::Code
    } else if CODE_SCHEMES.iter().any(|it| it.starts_with(&text)) {
        Start::Undecided(text)
    } else {
        Start::Harmless
    }
}
