//! Looks in an app's code for what can panic, since a panic ends the whole server, and for what skips a protection.
//!
//! It goes by tokens and not types, so it can be wrong about what a name means. A comment can allow a line, if it says
//! why.

use crate::finding::Finding;
use crate::lex::{self, Kind, Token};

pub const RULES: &[&str] = &[
    "unwrap",
    "expect",
    "panic",
    "unreachable",
    "todo",
    "assert",
    "index",
    "divide",
    "slice",
    "borrow",
    "exit",
    "leak",
    "html-raw",
    "no-csrf",
    "sql-script",
];

const INDEX_FIX: &str = "use `.get(..)`, which gives an `Option`";
const RAW_FIX: &str = "use `Html::text`, which escapes, or `{{ }}` in a template";
const CHECK_FIX: &str = "check the index against `.len()` first, and say so in `// coil: allow(slice) ..` above this line";

/// Methods of slices, vectors and strings that panic when an index is out of bounds, and what to use.
const INDEXED: &[(&str, &str)] = &[
    ("split_at", "use `split_at_checked`, which gives an `Option`"),
    ("split_at_mut", "use `split_at_mut_checked`, which gives an `Option`"),
    ("split_off", CHECK_FIX),
    ("swap_remove", CHECK_FIX),
    ("insert_str", CHECK_FIX),
    ("replace_range", CHECK_FIX),
    ("copy_within", CHECK_FIX),
];
/// Methods that panic when two slices differ in length.
const SAME_LENGTH: &[&str] = &["copy_from_slice", "clone_from_slice"];
/// Methods that panic when their size is zero.
const SIZED: &[&str] = &[
    "chunks",
    "chunks_mut",
    "chunks_exact",
    "chunks_exact_mut",
    "rchunks",
    "rchunks_mut",
    "rchunks_exact",
    "rchunks_exact_mut",
    "windows",
    "step_by",
];
/// Names that say a value is a map or a set, whose `remove` gives an `Option` or a `bool`.
const KEYED: &[&str] = &["session", "map", "set", "headers", "cookies", "params", "cache", "seen", "index", "by_id"];

struct Code<'a> {
    source: &'a str,
    /// With no comments.
    tokens: Vec<Token>,
}

impl<'a> Code<'a> {
    fn text(&self, index: usize) -> &'a str {
        self.tokens.get(index).map_or("", |it| it.text(self.source))
    }

    fn before(&self, index: usize) -> &'a str {
        index.checked_sub(1).map_or("", |it| self.text(it))
    }

    fn has(&self, index: usize, texts: &[&str]) -> bool {
        texts.iter().enumerate().all(|(offset, it)| self.text(index + offset) == *it)
    }

    /// The bracket that closes the one at `open`, or the last token.
    fn close(&self, open: usize) -> usize {
        let mut depth = 0;
        for index in open..self.tokens.len() {
            match self.text(index) {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return index;
            }
        }
        self.tokens.len().saturating_sub(1)
    }
}

/// The findings in one file.
pub fn lint(file: &str, source: &str) -> Vec<Finding> {
    let mut tokens = lex::all(source);
    let comments: Vec<Token> = tokens.iter().copied().filter(|it| it.kind == Kind::Comment).collect();
    tokens.retain(|it| it.kind != Kind::Comment);
    let code = Code { source, tokens };

    let mut findings = Vec::new();
    let mut index = 0;
    while index < code.tokens.len() {
        if let Some(end) = skip_tests(&code, index) {
            index = end + 1;
            continue;
        }
        // An import does nothing by itself, but it can give a name that the rules below wouldn't know.
        let import = skip_use(&code, index);
        let found = match import {
            Some(end) => look_at_use(&code, index, end),
            None => look(&code, index).map(|it| (index, it)),
        };
        if let Some((at, (rule, message, fix))) = found {
            let (line, column) = lex::position(source, code.tokens[at].start);
            findings.push(Finding {
                file: String::from(file),
                line,
                column,
                rule: String::from(rule),
                message,
                fix: String::from(fix),
            });
        }
        index = import.unwrap_or(index) + 1;
    }

    let notes: Vec<(usize, &str)> = comments
        .iter()
        .filter_map(|it| Some((lex::position(source, it.start).0, it.text(source).strip_prefix("//")?)))
        .collect();
    apply_allowances(file, &notes, findings)
}

type Found = (&'static str, String, &'static str);

/// What is wrong at a token: the rule, the message and the fix.
fn look(code: &Code, index: usize) -> Option<Found> {
    let text = code.text(index);
    let is_path = index >= 2 && code.has(index - 2, &[":", ":"]);
    let is_method = code.before(index) == "." || is_path;
    let is_macro = code.text(index + 1) == "!" && code.text(index + 2) != "=";
    let is_call = code.text(index + 1) == "(";
    let panics = |what: &str| format!("`{text}` panics {what}, and a panic ends the server");
    if code.tokens.get(index).is_some_and(|it| it.kind != Kind::Ident && it.kind != Kind::Punct) {
        return None;
    }
    match text {
        "unwrap" | "unwrap_err" if is_method => Some((
            "unwrap",
            format!("`{text}` panics when there is no value, and a panic ends the server"),
            "use `?`, `match`, `unwrap_or` or `ok_or(Error::NotFound)?`",
        )),
        "expect" | "expect_err" if is_method => Some((
            "expect",
            format!("`{text}` panics when there is no value, and a panic ends the server"),
            "use `?`, `match`, `unwrap_or` or `ok_or(Error::NotFound)?`",
        )),
        "panic" if is_macro => {
            Some(("panic", String::from("a panic ends the server"), "return an `Error`, such as `Error::Internal(..)`"))
        }
        "unreachable" if is_macro => Some((
            "unreachable",
            String::from("`unreachable!` panics if it is ever reached, and a panic ends the server"),
            "return an `Error`, or write the `match` so that no arm is left over",
        )),
        "todo" | "unimplemented" if is_macro => Some((
            "todo",
            format!("`{text}!` panics, and a panic ends the server"),
            "write this part, or return an `Error`",
        )),
        "assert" | "assert_eq" | "assert_ne" if is_macro => Some((
            "assert",
            format!("`{text}!` panics when it fails, and a panic ends the server"),
            "return an `Error`",
        )),
        "[" if is_index(code, index) => {
            let is_range = (index..code.close(index)).any(|it| code.has(it, &[".", "."]));
            let what = if is_range {
                "a slice panics when its range is out of bounds"
            } else {
                "an index panics when it is out of bounds"
            };
            Some(("index", format!("{what}, and a panic ends the server"), INDEX_FIX))
        }
        "/" | "%" if is_division(code, index) => {
            let what = if text == "/" { "a division" } else { "a remainder" };
            Some((
                "divide",
                format!("{what} panics when the divisor is 0, and a panic ends the server"),
                "use `checked_div` or `checked_rem`, which give an `Option`",
            ))
        }
        "div_euclid" | "rem_euclid" if is_method && !has_number(code, index + 1) => Some((
            "divide",
            panics("when the divisor is 0"),
            "use `checked_div_euclid` or `checked_rem_euclid`, which give an `Option`",
        )),
        _ if is_method && is_call && INDEXED.iter().any(|it| it.0 == text) => {
            // A map's `split_off` takes a key by reference.
            if text == "split_off" && code.text(index + 2) == "&" {
                return None;
            }
            let fix = INDEXED.iter().find(|it| it.0 == text).map_or(CHECK_FIX, |it| it.1);
            Some(("slice", panics("when its index is out of bounds"), fix))
        }
        _ if is_method && is_call && SAME_LENGTH.contains(&text) => Some((
            "slice",
            panics("when the two differ in length"),
            "compare the lengths first, and say so in `// coil: allow(slice) ..` above this line",
        )),
        _ if is_method && is_call && SIZED.contains(&text) && !has_number(code, index + 1) => Some((
            "slice",
            panics("when its size is 0"),
            "check that the size isn't 0 first, and say so in `// coil: allow(slice) ..` above this line",
        )),
        "remove" if is_method && is_call && takes_an_index(code, index) => {
            Some(("slice", panics("when its index is out of bounds, if this is a `Vec` or a `String`"), CHECK_FIX))
        }
        "swap" if code.before(index) == "." && is_call && takes_an_index(code, index) => {
            Some(("slice", panics("when an index is out of bounds"), CHECK_FIX))
        }
        "drain" if is_method && is_call && !code.has(index + 2, &[")"]) && !code.has(index + 2, &[".", ".", ")"]) => {
            Some(("slice", panics("when its range is out of bounds"), "use `.get(..)` for a part, or `drain(..)` for all"))
        }
        "borrow_mut" if is_method && is_call => Some((
            "borrow",
            panics("when the value is borrowed already"),
            "use `try_borrow_mut`, which gives a `Result`",
        )),
        "exit" | "abort" if is_exit(code, index) => Some((
            "exit",
            format!("`{text}` ends the whole server, for every visitor"),
            "return an `Error`, such as `Error::Internal(..)`",
        )),
        "leak" if is_method => Some((
            "leak",
            String::from(
                "`leak` keeps this memory for good, and makes text from a request look like text from the source code",
            ),
            "pass a `&str`, and give values to SQL with `Sql::bind`",
        )),
        "raw" if is_path && takes_a_value(code, index + 1) => Some((
            "html-raw",
            String::from("`Html::raw` takes this text as it is, so a visitor's text in it could run as a script"),
            RAW_FIX,
        )),
        "push_raw" if is_method && takes_a_value(code, index + 1) => Some((
            "html-raw",
            String::from("`push_raw` takes this text as it is, so a visitor's text in it could run as a script"),
            "use `push_text`, which escapes",
        )),
        "NoCsrf" => Some((
            "no-csrf",
            String::from("`NoCsrf` lets other sites send this request in a visitor's name"),
            "remove it, and put `@csrf(page.csrf)` in the form",
        )),
        "run_script" if is_method && takes_a_value(code, index + 1) => Some((
            "sql-script",
            String::from("`run_script` runs this text as SQL, so a visitor's text in it could change the database"),
            "use `Sql::new` with text from the source code, and `bind` for each value",
        )),
        _ => None,
    }
}

/// What an import hides: a new name for `NoCsrf`, or `exit` without its `process::`.
fn look_at_use(code: &Code, start: usize, end: usize) -> Option<(usize, Found)> {
    let has_process = (start..end).any(|it| code.text(it) == "process");
    for index in start..end {
        let text = code.text(index);
        if text == "NoCsrf" && code.text(index + 1) == "as" {
            return Some((
                index,
                (
                    "no-csrf",
                    String::from("this gives `NoCsrf` another name, and it lets other sites send a request in a visitor's name"),
                    "remove the `as`, so that each use of it says what it is",
                ),
            ));
        }
        if has_process && (text == "exit" || text == "abort") {
            return Some((
                index,
                (
                    "exit",
                    format!("`{text}` ends the whole server, for every visitor"),
                    "return an `Error`, such as `Error::Internal(..)`",
                ),
            ));
        }
    }
    None
}

/// Whether this is `process::exit(..)`, or a call of an `exit` that may be it.
fn is_exit(code: &Code, index: usize) -> bool {
    let is_path = index >= 2 && code.has(index - 2, &[":", ":"]);
    let is_call = code.text(index + 1) == "(";
    if is_path {
        return is_call || (index >= 3 && code.text(index - 3) == "process");
    }
    is_call && !matches!(code.before(index), "." | "fn")
}

/// Whether a `/` or a `%` divides by what could be zero. A number, a constant and a float can't panic.
fn is_division(code: &Code, index: usize) -> bool {
    const ENDS: &[&str] = &[";", ",", "{", "}", "+", "-", "*", "/", "%", "<", ">", "=", "&", "|", "^"];
    let is_float = |at: usize| {
        let text = code.text(at);
        match code.tokens.get(at).map(|it| it.kind) {
            Some(Kind::Number) => text.contains('.') || text.ends_with("f64") || text.ends_with("f32"),
            Some(Kind::Ident) => text.contains("f64") || text.contains("f32"),
            _ => false,
        }
    };
    let first = if code.text(index + 1) == "=" { index + 2 } else { index + 1 };
    if index == 0 || is_nonzero(code, first) || is_constant(code, first) {
        return false;
    }
    // `a as f64 / b`, `a / f64::from(b)` and `a.as_secs_f64() / b` divide floats, which gives no panic.
    let mut depth = 0;
    for at in first..code.tokens.len() {
        match code.text(at) {
            "(" | "[" => depth += 1,
            ")" | "]" if depth == 0 => break,
            ")" | "]" => depth -= 1,
            text if depth == 0 && ENDS.contains(&text) => break,
            _ if is_float(at) => return false,
            _ => {}
        }
    }
    let mut depth = 0;
    for at in (0..index).rev() {
        match code.text(at) {
            ")" | "]" => depth += 1,
            "(" | "[" if depth == 0 => break,
            "(" | "[" => depth -= 1,
            text if depth == 0 && ENDS.contains(&text) => break,
            _ if is_float(at) => return false,
            _ => {}
        }
    }
    true
}

/// Whether a token is a number other than zero.
fn is_nonzero(code: &Code, index: usize) -> bool {
    let is_number = code.tokens.get(index).is_some_and(|it| it.kind == Kind::Number);
    is_number && code.text(index).chars().any(|c| matches!(c, '1'..='9'))
}

/// Whether a token is a name such as `PAGE_SIZE`, alone.
fn is_constant(code: &Code, index: usize) -> bool {
    let text = code.text(index);
    let is_upper = text.len() > 1 && text.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    is_upper && !matches!(code.text(index + 1), "(" | ":" | "." | "[" | "!")
}

/// Whether a call's only argument is a number other than zero, or a constant.
fn has_number(code: &Code, open: usize) -> bool {
    code.text(open) == "(" && (is_nonzero(code, open + 1) || is_constant(code, open + 1)) && code.text(open + 2) == ")"
}

/// Whether `remove` or `swap` takes a place in a `Vec`, and not a key of a map, which comes as a reference or as text.
fn takes_an_index(code: &Code, index: usize) -> bool {
    let first = code.tokens.get(index + 2);
    let is_key = code.text(index + 2) == "&" || first.is_some_and(|it| matches!(it.kind, Kind::Str | Kind::Char));
    let owner = index.checked_sub(2).map_or("", |it| code.text(it)).to_ascii_lowercase();
    let is_keyed = KEYED.iter().any(|it| owner == *it || owner.ends_with(&format!("_{it}")) || owner.ends_with("map"));
    !is_key && !is_keyed && code.text(index + 2) != ")"
}

/// Whether a `[` indexes what is before it. An array, a type, a pattern or an attribute has no value there.
fn is_index(code: &Code, index: usize) -> bool {
    const KEYWORDS: &str = "as break const continue dyn else for if impl in let loop match move mut ref return static unsafe where while yield";
    let Some(before) = index.checked_sub(1).and_then(|it| code.tokens.get(it)) else {
        return false;
    };
    let text = before.text(code.source);
    let is_value = match before.kind {
        Kind::Ident => !KEYWORDS.split(' ').any(|it| it == text),
        Kind::Str => true,
        _ => matches!(text, ")" | "]" | "?"),
    };
    // `a[..]` is all of it, which is always there.
    is_value && !code.has(index, &["[", ".", ".", "]"])
}

/// Whether a call's argument is more than a string in the source.
fn takes_a_value(code: &Code, open: usize) -> bool {
    if code.text(open) != "(" {
        return true;
    }
    let mut has_string = false;
    for token in &code.tokens[open + 1..code.close(open)] {
        match token.kind {
            Kind::Str => has_string = true,
            Kind::Ident if !["String", "from", "to_string", "to_owned", "into", "include_str"].contains(&token.text(code.source)) => {
                return true;
            }
            _ => {}
        }
    }
    !has_string
}

/// The end of an item that only tests have.
fn skip_tests(code: &Code, index: usize) -> Option<usize> {
    if !code.has(index, &["#", "["]) {
        return None;
    }
    let is_test = code.has(index + 2, &["test", "]"])
        || code.has(index + 2, &["cfg", "(", "test", ")"])
        || code.has(index + 2, &["cfg", "(", "all", "(", "test"]);
    if !is_test {
        return None;
    }
    let mut at = code.close(index + 1) + 1;
    while at < code.tokens.len() {
        match code.text(at) {
            ";" => return Some(at),
            "{" => return Some(code.close(at)),
            "(" | "[" => at = code.close(at) + 1,
            _ => at += 1,
        }
    }
    Some(at)
}

/// The end of an import, which does nothing by itself.
fn skip_use(code: &Code, index: usize) -> Option<usize> {
    let is_item = matches!(code.before(index), "" | ";" | "}" | "{" | "pub" | ")" | "]");
    if code.text(index) != "use" || !is_item {
        return None;
    }
    (index..code.tokens.len()).find(|&it| code.text(it) == ";")
}

/// Drops what a comment on the lines right above allows. `notes` has each comment's line, and its text after the `//`.
pub fn apply_allowances(file: &str, notes: &[(usize, &str)], findings: Vec<Finding>) -> Vec<Finding> {
    let mut allowed: Vec<(usize, Vec<&str>)> = Vec::new();
    let mut kept = Vec::new();
    for &(line, text) in notes {
        let Some(rest) = text.trim().strip_prefix("coil:") else {
            continue;
        };
        match read_allowance(rest.trim()) {
            Ok(rules) => allowed.push((line, rules)),
            Err((message, fix)) => kept.push(Finding {
                file: String::from(file),
                line,
                column: 1,
                rule: String::from("allow"),
                message,
                fix,
            }),
        }
    }
    for finding in findings {
        let mut line = finding.line;
        let mut is_allowed = false;
        // Several such comments can be above one another.
        while let Some((above, rules)) = allowed.iter().find(|it| it.0 + 1 == line) {
            is_allowed |= rules.contains(&finding.rule.as_str());
            line = *above;
        }
        if !is_allowed {
            kept.push(finding);
        }
    }
    kept.sort_by_key(|it| (it.line, it.column));
    kept
}

/// The rules in `allow(index, unwrap) because ..`, or a message and a fix.
fn read_allowance(text: &str) -> Result<Vec<&str>, (String, String)> {
    let example = String::from("write `// coil: allow(rule) reason`");
    let Some((list, reason)) = text.strip_prefix("allow(").and_then(|it| it.split_once(')')) else {
        return Err((String::from("this comment isn't one that `coil check` knows"), example));
    };
    let rules: Vec<&str> = list.split(',').map(str::trim).collect();
    for rule in &rules {
        if !RULES.contains(rule) {
            return Err((format!("there is no rule `{rule}` to allow"), format!("the rules are {}", RULES.join(", "))));
        }
    }
    if !reason.contains(|c: char| c.is_alphanumeric()) {
        return Err((String::from("an allowance needs a reason, and does nothing without one"), example));
    }
    Ok(rules)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule and the place of each finding.
    fn found(source: &str) -> Vec<String> {
        lint("src/a.rs", source).iter().map(|it| format!("{} {}:{}", it.rule, it.line, it.column)).collect()
    }

    #[test]
    fn finds_what_can_panic() {
        assert_eq!(found("a.unwrap();\n b.expect(\"c\");"), ["unwrap 1:3", "expect 2:4"]);
        assert_eq!(found("a.map(Option::unwrap)"), ["unwrap 1:15"]);
        assert_eq!(
            found("panic!(); unreachable!(); todo!(); unimplemented!(); assert_eq!(a, b);"),
            ["panic 1:1", "unreachable 1:11", "todo 1:27", "todo 1:36", "assert 1:54",]
        );
        assert_eq!(
            found("a[0]; b()[1]; c[0][1]; &d[1..]; e?[2]; \"f\"[..2]"),
            ["index 1:2", "index 1:10", "index 1:16", "index 1:19", "index 1:26", "index 1:35", "index 1:43",]
        );
        assert!(lint("a", "&a[1..]")[0].message.starts_with("a slice"));
        assert!(lint("a", "a[1]")[0].message.starts_with("an index"));
    }

    #[test]
    fn leaves_harmless_code_alone() {
        for source in [
            "a.unwrap_or(1); a.unwrap_or_default(); fn unwrap() {} let expect = 1;",
            "let a: [u8; 2] = [1, 2]; let [b, c] = a; for d in [1] {} return [1]; vec![1]; &mut [1]; &'a [u8]",
            "#[derive(Debug)] struct A<'a>(&'a [u8]); impl T for [u8] {} fn f(a: &[u8]) -> [u8; 1] {}",
            "&a[..]; if panic != b {} debug(panic);",
            "// a.unwrap()\n/* b[0] */ \"c.unwrap() d[0]\"; r#\"panic!()\"#",
            "use coil::Guard::NoCsrf;",
        ] {
            assert_eq!(found(source), Vec::<String>::new(), "{source}");
        }
    }

    #[test]
    fn skips_tests() {
        assert_eq!(found("#[cfg(test)]\nmod tests { fn f() { a.unwrap(); } }\nb[0]"), ["index 3:2"]);
        assert_eq!(found("#[cfg(test)] use a::b; b[0]"), ["index 1:25"]);
        assert_eq!(found("#[test]\n#[ignore]\nfn f(a: [u8; 2]) { a.unwrap(); } b[0]"), ["index 3:35"]);
        assert_eq!(found("#[cfg(all(test, unix))] mod t { panic!() }"), Vec::<String>::new());
        assert_eq!(found("#[cfg(not(test))] fn f() { panic!() }"), ["panic 1:28"]);
    }

    #[test]
    fn finds_what_skips_a_protection() {
        assert_eq!(found("post \"/a\" => a::b, [NoCsrf];"), ["no-csrf 1:21"]);
        assert_eq!(
            found("Html::raw(a); coil::Html::raw(format!(\"{a}\")); x.push_raw(&b)"),
            ["html-raw 1:7", "html-raw 1:27", "html-raw 1:50",]
        );
        assert_eq!(
            found("Html::raw(String::from(\"<b>\")); Html::raw(\"<b>\".to_string()); x.push_raw(\"<b>\")"),
            Vec::<String>::new()
        );
        assert_eq!(found("a.map(Html::raw)"), ["html-raw 1:13"]);
    }

    #[test]
    fn finds_a_raw_call_under_any_name() {
        for source in [
            "use coil::Html as H;\nfn a(x: String) -> H { H::raw(x) }",
            "fn a(x: String) -> coil::Html {\n<coil::Html>::raw(x) }",
            "type H = Html;\nfn a(x: String) -> H { H::raw(x) }",
            "fn a(x: String) -> Html { let f = Html::\n raw; f(x) }",
            "fn a(x: &str) -> Html { let mut out = Html::new();\nout.push_raw(x); out }",
            "fn a(x: &str, out: &mut Html) {\nHtml::push_raw(out, x) }",
            "fn a(x: &str, out: &mut Html) {\nlet f = Html::push_raw; f(out, x) }",
            // What `{!! Html::raw(String::from(x)) !!}` and `{{ { out.push_raw(x); \"\" } }}` become.
            "fn a() {\nout.push_html(&(Html::raw(String::from(x)))); }",
            "fn a() {\nout.push_text(&format!(\"{}\", { out.push_raw(x); \"\" })); }",
            "fn a() {\nout.push_html(&({ type H = Html; H::raw(String::from(x)) })); }",
        ] {
            let found = lint("src/a.rs", source);
            let rules: Vec<(&str, usize)> = found.iter().map(|it| (it.rule.as_str(), it.line)).collect();
            assert_eq!(rules, [("html-raw", 2)], "{source}");
        }
        assert_eq!(found("H::raw(\"<b>\"); x.push_raw(\"<b>\"); let raw = 1; a.raw; raw(x); Html::raw(include_str!(\"a.html\"))"), Vec::<String>::new());
    }

    #[test]
    fn finds_no_csrf_under_any_name() {
        assert_eq!(found("use coil::Guard::NoCsrf as Free;\nconst R: &[Guard] = &[Free];"), ["no-csrf 1:18"]);
        assert_eq!(found("use coil::Guard::{Auth, NoCsrf as Free};"), ["no-csrf 1:25"]);
        assert_eq!(found("use coil::Guard as G;\nconst R: G = G::NoCsrf;"), ["no-csrf 2:17"]);
        assert_eq!(found("use coil::Guard::*;\nconst FREE: Guard = NoCsrf;"), ["no-csrf 2:21"]);
        assert_eq!(found("coil::routes! { post \"/a\" => a, [NoCsrf]; }"), ["no-csrf 1:34"]);
        assert!(lint("a", "use coil::Guard::NoCsrf as Free;")[0].fix.starts_with("remove the `as`"));
    }

    #[test]
    fn finds_a_division_that_could_be_by_zero() {
        assert_eq!(found("a / b; a % b; a /= b; a %= b.len(); a / (b - 1); a / 0; a % -1"), [
            "divide 1:3", "divide 1:10", "divide 1:17", "divide 1:25", "divide 1:39", "divide 1:52", "divide 1:59",
        ]);
        assert_eq!(found("a.div_euclid(b); a.rem_euclid(b); i64::rem_euclid(a, b)"), ["divide 1:3", "divide 1:20", "divide 1:40"]);
        assert!(lint("a", "a % b")[0].message.starts_with("a remainder panics when the divisor is 0"));
        for source in [
            "a / 2; a % 10; a /= 3; a / 1_000; a / 0x10; a.rem_euclid(7); a.div_euclid(PAGE)",
            "a / PAGE_SIZE; a % PER_ROW; a / 2.5; a as f64 / b as f64; a / b as f64; total / f64::from(count)",
            "(a as f64) / b; a.as_secs_f64() / b; a / b.as_secs_f32(); 1.0 / x; x / 1e3_f64",
            "\"a / b % c\"; // a / b\n/* a % b */ r\"a/b\"",
        ] {
            assert_eq!(found(source), Vec::<String>::new(), "{source}");
        }
        assert_eq!(found("// coil: allow(divide) the list isn't empty\nsum / count"), Vec::<String>::new());
    }

    #[test]
    fn finds_methods_that_panic() {
        assert_eq!(found("a.split_at(n); a.split_at_mut(1); a.swap_remove(0); a.split_off(n); a.insert_str(i, b)"), [
            "slice 1:3", "slice 1:18", "slice 1:37", "slice 1:55", "slice 1:71",
        ]);
        assert_eq!(found("a.copy_from_slice(b); a.clone_from_slice(&b); a.replace_range(..n, b); a.copy_within(1.., 0)"), [
            "slice 1:3", "slice 1:25", "slice 1:49", "slice 1:74",
        ]);
        assert_eq!(found("a.chunks(n); a.windows(a.len()); a.chunks_exact(0); (0..9).step_by(n); <[u8]>::chunks(a, n)"), [
            "slice 1:3", "slice 1:16", "slice 1:36", "slice 1:60", "slice 1:80",
        ]);
        assert_eq!(found("a.remove(0); a.remove(i); self.items.remove(at); a.swap(i, j); a.drain(..n); a.drain(1..)"), [
            "slice 1:3", "slice 1:16", "slice 1:38", "slice 1:52", "slice 1:66", "slice 1:80",
        ]);
        assert_eq!(found("a.borrow_mut(); RefCell::borrow_mut(&a)"), ["borrow 1:3", "borrow 1:26"]);
        assert!(lint("a", "a.split_at(n)")[0].fix.starts_with("use `split_at_checked`"));
        for source in [
            "a.chunks(2); a.windows(SIZE); a.step_by(10); a.drain(..); a.drain(); a.split_off(&key)",
            "map.remove(&key); a.remove(\"name\"); ctx.session.remove(name); self.by_name_map.remove(key); headers.remove(k)",
            "std::mem::swap(&mut a, &mut b); a.swap(&b); a.borrow(); a.try_borrow_mut(); fn remove(at: usize) {}",
            "fs::remove_file(path); a.remove_entry(k); let split_at = 1; a.split_at_checked(n); a.chunk_by(f)",
        ] {
            assert_eq!(found(source), Vec::<String>::new(), "{source}");
        }
        assert_eq!(found("// coil: allow(slice) i is below the length\nitems.remove(i)"), Vec::<String>::new());
    }

    #[test]
    fn finds_what_ends_or_fools_the_server() {
        assert_eq!(found("std::process::exit(1); process::abort(); a.map(std::process::exit); exit(2); abort()"), [
            "exit 1:15", "exit 1:33", "exit 1:62", "exit 1:69", "exit 1:78",
        ]);
        assert_eq!(found("use std::process::exit;"), ["exit 1:19"]);
        assert_eq!(found("use std::process::{Command, abort as stop};"), ["exit 1:29"]);
        assert_eq!(found("use std::process as p;\np::exit(1)"), ["exit 2:4"]);
        assert_eq!(found("Sql::new(x.leak()); Box::leak(b); String::leak(a); let f = Vec::leak;"), [
            "leak 1:12", "leak 1:26", "leak 1:43", "leak 1:65",
        ]);
        assert_eq!(found("db.run_script(&format!(\"drop table {x}\")); db.run_script(&sql); Db::run_script(db, x)"), [
            "sql-script 1:4", "sql-script 1:47", "sql-script 1:69",
        ]);
        for source in [
            "db.run_script(\"create table a (n int)\"); db.run_script(include_str!(\"a.sql\"))",
            "fn exit() {} a.exit(); let exit = 1; let leak = 2; use std::process::Command; self.abort()",
        ] {
            assert_eq!(found(source), Vec::<String>::new(), "{source}");
        }
        for rule in RULES {
            assert_eq!(found(&format!("// coil: allow({rule}) why\na")), Vec::<String>::new());
        }
    }

    #[test]
    fn allows_a_line_with_a_reason() {
        assert_eq!(found("// coil: allow(index) it has 4 items\na[0]; b.unwrap()"), ["unwrap 2:9"]);
        assert_eq!(found("// coil: allow(index, unwrap) it has 4 items\na[0]; b.unwrap()"), Vec::<String>::new());
        assert_eq!(
            found("// coil: allow(index) four\n// coil: allow(unwrap) set\na[0]; b.unwrap()"),
            Vec::<String>::new()
        );
        assert_eq!(found("// coil: allow(index) it has 4 items\n\na[0]"), ["index 3:2"]);
        assert_eq!(found("// coil: allow(index)\na[0]"), ["allow 1:1", "index 2:2"]);
        assert_eq!(found("// coil: allow(index) --\na[0]"), ["allow 1:1", "index 2:2"]);
        assert_eq!(found("// coil: allow(indexes) why\na[0]"), ["allow 1:1", "index 2:2"]);
        assert_eq!(found("\"// coil: allow(index) why\";\na[0]"), ["index 2:2"]);
    }
}
