//! Looks in an app's code for what can panic, since a panic ends the whole server, and for what skips a protection.
//!
//! It goes by tokens and not types, so it can be wrong about what a name means. A comment can allow a line, if it says
//! why.

use crate::finding::Finding;
use crate::lex::{self, Kind, Token};

pub const RULES: &[&str] =
    &["unwrap", "expect", "panic", "unreachable", "todo", "assert", "index", "html-raw", "no-csrf"];

const INDEX_FIX: &str = "use `.get(..)`, which gives an `Option`";
const RAW_FIX: &str = "use `Html::text`, which escapes, or `{{ }}` in a template";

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
        if let Some(end) = skip_tests(&code, index).or_else(|| skip_use(&code, index)) {
            index = end + 1;
            continue;
        }
        if let Some((rule, message, fix)) = look(&code, index) {
            let (line, column) = lex::position(source, code.tokens[index].start);
            findings.push(Finding {
                file: String::from(file),
                line,
                column,
                rule: String::from(rule),
                message,
                fix: String::from(fix),
            });
        }
        index += 1;
    }

    let notes: Vec<(usize, &str)> = comments
        .iter()
        .filter_map(|it| Some((lex::position(source, it.start).0, it.text(source).strip_prefix("//")?)))
        .collect();
    apply_allowances(file, &notes, findings)
}

/// What is wrong at a token: the rule, the message and the fix.
fn look(code: &Code, index: usize) -> Option<(&'static str, String, &'static str)> {
    let text = code.text(index);
    let is_method = matches!(code.before(index), "." | ":");
    let is_macro = code.text(index + 1) == "!" && code.text(index + 2) != "=";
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
        "raw" if index >= 3 && code.has(index - 3, &["Html", ":", ":"]) && takes_a_value(code, index + 1) => Some((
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
        _ => None,
    }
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
            Kind::Ident if !["String", "from", "to_string", "to_owned", "into"].contains(&token.text(code.source)) => {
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
