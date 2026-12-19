//! A small lexer for Rust source. The template compiler uses it to find where an expression ends, and the lints use it
//! to skip comments and strings.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ident,
    Number,
    Str,
    Char,
    Lifetime,
    Comment,
    Punct,
    /// A string or a block comment with no end, or a lone single quote.
    Broken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: Kind,
    pub start: usize,
    pub end: usize,
}

impl Token {
    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        &source[self.start..self.end]
    }
}

/// The first token at or after `at`, which must be a char boundary.
pub fn next(source: &str, at: usize) -> Option<Token> {
    let rest = &source[at..];
    let start = at + rest.find(|c: char| !c.is_whitespace())?;
    let (kind, length) = measure(&source[start..]);
    Some(Token { kind, start, end: start + length })
}

pub fn all(source: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(token) = next(source, at) {
        at = token.end;
        tokens.push(token);
    }
    tokens
}

fn measure(text: &str) -> (Kind, usize) {
    let first = text.chars().next().unwrap_or(' ');
    if text.starts_with("//") {
        return (Kind::Comment, text.find('\n').unwrap_or(text.len()));
    }
    if text.starts_with("/*") {
        return block_comment(text);
    }
    if let Some(found) = prefixed_literal(text) {
        return found;
    }
    if first == '"' {
        return string(text, 0);
    }
    if first == '\'' {
        return quote(text);
    }
    if first.is_ascii_digit() {
        return (Kind::Number, number(text));
    }
    if is_name(first) {
        let raw = if text.starts_with("r#") { 2 } else { 0 };
        return (Kind::Ident, raw + name_length(&text[raw..]));
    }
    (Kind::Punct, first.len_utf8())
}

pub fn is_name(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

fn name_length(text: &str) -> usize {
    text.find(|c| !is_name(c)).unwrap_or(text.len())
}

/// `1`, `0xff_u8`, `1.5` and `1e3`, but only the `1` of `1..2` and of `1.max(2)`.
fn number(text: &str) -> usize {
    let whole = name_length(text);
    let rest = &text[whole..];
    if rest.starts_with('.') && rest[1..].starts_with(|c: char| c.is_ascii_digit()) {
        return whole + 1 + name_length(&rest[1..]);
    }
    whole
}

/// `r".."`, `r#".."#`, `b".."`, `br".."`, `c".."`, `cr".."` and `b'..'`.
fn prefixed_literal(text: &str) -> Option<(Kind, usize)> {
    if text.starts_with("b'") {
        let (kind, length) = quote(&text[1..]);
        return Some((if kind == Kind::Lifetime { Kind::Broken } else { kind }, length + 1));
    }
    for prefix in ["r", "br", "cr"] {
        if let Some(rest) = text.strip_prefix(prefix) {
            let marks = rest.len() - rest.trim_start_matches('#').len();
            if rest[marks..].starts_with('"') {
                let open = prefix.len() + marks + 1;
                let close = format!("\"{}", "#".repeat(marks));
                return Some(match text[open..].find(&close) {
                    Some(length) => (Kind::Str, open + length + close.len()),
                    None => (Kind::Broken, text.len()),
                });
            }
        }
    }
    if text.starts_with("b\"") || text.starts_with("c\"") {
        return Some(string(text, 1));
    }
    None
}

/// A string whose opening quote is at `open`.
fn string(text: &str, open: usize) -> (Kind, usize) {
    let mut is_escaped = false;
    for (at, c) in text.char_indices().skip(open + 1) {
        if is_escaped {
            is_escaped = false;
        } else if c == '\\' {
            is_escaped = true;
        } else if c == '"' {
            return (Kind::Str, at + 1);
        }
    }
    (Kind::Broken, text.len())
}

/// Either a character, as `'a'` and `'\''`, or a lifetime, as `'a`.
fn quote(text: &str) -> (Kind, usize) {
    let mut chars = text.char_indices().skip(1);
    let Some((_, first)) = chars.next() else {
        return (Kind::Broken, text.len());
    };
    if first == '\\' {
        chars.next();
        return match chars.find(|&(_, c)| c == '\'' || c == '\n') {
            Some((at, '\'')) => (Kind::Char, at + 1),
            _ => (Kind::Broken, 1),
        };
    }
    match chars.next() {
        Some((at, '\'')) if first != '\'' => (Kind::Char, at + 1),
        _ if is_name(first) => (Kind::Lifetime, 1 + name_length(&text[1..])),
        _ => (Kind::Broken, 1),
    }
}

fn block_comment(text: &str) -> (Kind, usize) {
    let mut depth = 0;
    let mut at = 0;
    while at < text.len() {
        if text[at..].starts_with("/*") {
            depth += 1;
            at += 2;
        } else if text[at..].starts_with("*/") {
            depth -= 1;
            at += 2;
            if depth == 0 {
                return (Kind::Comment, at);
            }
        } else {
            at += text[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    (Kind::Broken, text.len())
}

pub fn is_keyword(word: &str) -> bool {
    const KEYWORDS: &str = "as async await break const continue crate dyn else enum extern false fn for if impl in let \
        loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while \
        abstract become box do final gen macro override priv try typeof unsized virtual yield";
    KEYWORDS.split_whitespace().any(|it| it == word)
}

/// The line and the column of a place in a text, both from 1. A column counts characters.
pub fn position(source: &str, at: usize) -> (usize, usize) {
    let before = &source[..at];
    let line_start = before.rfind('\n').map_or(0, |it| it + 1);
    (before.matches('\n').count() + 1, before[line_start..].chars().count() + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<(Kind, &str)> {
        all(source).iter().map(|it| (it.kind, it.text(source))).collect()
    }

    #[test]
    fn tells_strings_characters_and_lifetimes_apart() {
        assert_eq!(
            kinds(r##"f("a\")", 'x', '\'', &'a b, r#"c"d"#, b'\n')"##),
            [
                (Kind::Ident, "f"),
                (Kind::Punct, "("),
                (Kind::Str, r#""a\")""#),
                (Kind::Punct, ","),
                (Kind::Char, "'x'"),
                (Kind::Punct, ","),
                (Kind::Char, r"'\''"),
                (Kind::Punct, ","),
                (Kind::Punct, "&"),
                (Kind::Lifetime, "'a"),
                (Kind::Ident, "b"),
                (Kind::Punct, ","),
                (Kind::Str, r##"r#"c"d"#"##),
                (Kind::Punct, ","),
                (Kind::Char, r"b'\n'"),
                (Kind::Punct, ")"),
            ]
        );
    }

    #[test]
    fn skips_comments_and_reports_what_never_ends() {
        assert_eq!(
            kinds("a /* b /* c */ */ // d\ne"),
            [(Kind::Ident, "a"), (Kind::Comment, "/* b /* c */ */"), (Kind::Comment, "// d"), (Kind::Ident, "e"),]
        );
        assert_eq!(kinds("\"abc"), [(Kind::Broken, "\"abc")]);
        assert_eq!(
            kinds("'é' 1.5 1..2 r#type"),
            [
                (Kind::Char, "'é'"),
                (Kind::Number, "1.5"),
                (Kind::Number, "1"),
                (Kind::Punct, "."),
                (Kind::Punct, "."),
                (Kind::Number, "2"),
                (Kind::Ident, "r#type"),
            ]
        );
    }

    #[test]
    fn counts_characters_in_a_column() {
        assert_eq!(position("é\naéb", 6), (2, 3));
    }
}
