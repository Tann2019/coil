//! Percent encoding, and the pairs of a query or a form.

use crate::Pairs;

/// The most pairs that a query or a form can have. Later ones are ignored.
pub const MAX_PAIRS: usize = 200;

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte.wrapping_sub(b'0')),
        b'a'..=b'f' => Some(byte.wrapping_sub(b'a').wrapping_add(10)),
        b'A'..=b'F' => Some(byte.wrapping_sub(b'A').wrapping_add(10)),
        _ => None,
    }
}

/// The byte that `%XY` stands for, if `at` is where its `%` is.
fn escaped_byte(bytes: &[u8], at: usize) -> Option<u8> {
    let high = hex_digit(*bytes.get(at.checked_add(1)?)?)?;
    let low = hex_digit(*bytes.get(at.checked_add(2)?)?)?;
    Some((high << 4) | low)
}

/// Decodes a part of a query or a form. A bad escape stays as it is, and bytes that aren't UTF-8 become U+FFFD.
pub fn decode_component(text: &str) -> String {
    decode_lossy(text, true)
}

pub(crate) fn decode_lossy(text: &str, plus_is_space: bool) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let mut step = 1;
        if byte == b'+' && plus_is_space {
            out.push(b' ');
        } else if byte == b'%' {
            match escaped_byte(bytes, at) {
                Some(decoded) => {
                    out.push(decoded);
                    step = 3;
                }
                None => out.push(byte),
            }
        } else {
            out.push(byte);
        }
        at = at.saturating_add(step);
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Decodes the path of a URL. It gives `None` for a bad escape, text that isn't UTF-8, a control character, or an
/// escaped slash, which would otherwise look like one that separates two segments.
pub fn decode_path(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let mut step = 1;
        let mut decoded = byte;
        if byte == b'%' {
            decoded = escaped_byte(bytes, at)?;
            step = 3;
            if decoded == b'/' {
                return None;
            }
        }
        if decoded < b' ' || decoded == 0x7f {
            return None;
        }
        out.push(decoded);
        at = at.saturating_add(step);
    }
    String::from_utf8(out).ok()
}

fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~')
}

/// Appends `byte` as `%XY`.
pub(crate) fn push_escaped(out: &mut String, byte: u8) {
    out.push('%');
    for digit in [byte >> 4, byte & 15] {
        out.push(match digit {
            0..=9 => char::from(b'0'.wrapping_add(digit)),
            _ => char::from(b'A'.wrapping_add(digit.wrapping_sub(10))),
        });
    }
}

/// Encodes text for one value in a query, or for one segment of a path.
pub fn encode_component(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if is_unreserved(byte) {
            out.push(char::from(byte));
        } else {
            push_escaped(&mut out, byte);
        }
    }
    out
}

/// Encodes a decoded path, and keeps its slashes. The result is ASCII, with no space or control character.
pub fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte == b'/' || is_unreserved(byte) {
            out.push(char::from(byte));
        } else {
            push_escaped(&mut out, byte);
        }
    }
    out
}

/// Reads `a=1&b=2`. At most `MAX_PAIRS` are kept.
pub fn parse_pairs(text: &str) -> Pairs {
    let mut pairs = Vec::new();
    for part in text.split('&') {
        if part.is_empty() {
            continue;
        }
        if pairs.len() >= MAX_PAIRS {
            break;
        }
        let (name, value) = part.split_once('=').unwrap_or((part, ""));
        pairs.push((decode_component(name), decode_component(value)));
    }
    pairs
}

/// Writes pairs as `a=1&b=2`, which `parse_pairs` reads back.
pub fn encode_pairs(pairs: &[(String, String)]) -> String {
    let mut out = String::new();
    for (name, value) in pairs {
        if !out.is_empty() {
            out.push('&');
        }
        out.push_str(&encode_component(name));
        out.push('=');
        out.push_str(&encode_component(value));
    }
    out
}

#[cfg(all(test, not(feature = "rattle")))]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Pairs {
        list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn decodes_components() {
        assert_eq!(decode_component("a+b%20c%2Bd"), "a b c+d");
        assert_eq!(decode_component("caf%C3%A9 é"), "café é");
        assert_eq!(decode_component("%F0%9F%A6%80"), "🦀");
    }

    #[test]
    fn keeps_bad_escapes_and_replaces_bad_utf8() {
        assert_eq!(decode_component("%"), "%");
        assert_eq!(decode_component("100%"), "100%");
        assert_eq!(decode_component("%2"), "%2");
        assert_eq!(decode_component("%zz%+1"), "%zz% 1");
        assert_eq!(decode_component("%é"), "%é");
        assert_eq!(decode_component("%FF%C3"), "\u{FFFD}\u{FFFD}");
        // An overlong slash isn't a slash.
        assert!(!decode_component("%C0%AF").contains('/'));
    }

    #[test]
    fn decodes_paths_strictly() {
        assert_eq!(decode_path("/a%20b/caf%C3%A9+"), Some("/a b/café+".to_string()));
        for bad in ["/%", "/%2", "/%zz", "/%FF", "/%C0%AF", "/a%2Fb", "/a%2fb", "/%00", "/%0a", "/%0D", "/%7F", "/a\nb"] {
            assert_eq!(decode_path(bad), None, "{bad}");
        }
    }

    #[test]
    fn decodes_only_once() {
        assert_eq!(decode_path("/%252e%252e"), Some("/%2e%2e".to_string()));
        assert_eq!(decode_component("%2541"), "%41");
    }

    #[test]
    fn encodes_every_character_back() {
        let odd = "a b&c=d/é?#%+\"'<>\r\n\0🦀~";
        assert_eq!(decode_component(&encode_component(odd)), odd);
        assert!(encode_component(odd).bytes().all(|b| is_unreserved(b) || b == b'%'));
        assert_eq!(encode_path("/a b/é%"), "/a%20b/%C3%A9%25");
        assert_eq!(decode_path(&encode_path("/a b/é%")), Some("/a b/é%".to_string()));
    }

    #[test]
    fn reads_pairs() {
        assert_eq!(parse_pairs(""), pairs(&[]));
        assert_eq!(parse_pairs("&&a=1&b&=c&d=e=f&"), pairs(&[("a", "1"), ("b", ""), ("", "c"), ("d", "e=f")]));
        assert_eq!(parse_pairs("a=1&a=2"), pairs(&[("a", "1"), ("a", "2")]));
        let list = pairs(&[("a&b", "c=d"), ("é", ""), ("", "x y")]);
        assert_eq!(parse_pairs(&encode_pairs(&list)), list);
    }

    #[test]
    fn limits_pairs() {
        let many = "a=1&".repeat(MAX_PAIRS + 50);
        assert_eq!(parse_pairs(&many).len(), MAX_PAIRS);
    }
}
