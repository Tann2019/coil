//! Writing JSON by hand.

/// Text as a JSON string, with its quotes.
pub fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len().saturating_add(2));
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // The angle bracket keeps `</script>` out, for JSON inside a page.
            '<' | '\u{2028}' | '\u{2029}' => push_code(&mut out, c),
            _ if c < ' ' || c == '\u{7f}' => push_code(&mut out, c),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn push_code(out: &mut String, c: char) {
    out.push_str(&format!("\\u{:04x}", u32::from(c)));
}

#[cfg(all(test, not(feature = "rattle")))]
mod tests {
    use super::json_string;

    #[test]
    fn escapes_strings() {
        assert_eq!(json_string("a\"b\\c\n\u{1}é</s>"), "\"a\\\"b\\\\c\\n\\u0001é\\u003c/s>\"");
        assert_eq!(json_string(""), "\"\"");
    }
}
