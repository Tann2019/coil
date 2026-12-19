//! The twin of `src/lib.rt` for rustc, written on its own. It proves nothing, but `factory/compare_twin.py` compares the
//! two, and the definitions in `specs/`, on millions of inputs.

pub fn escape_bytes(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for &byte in text {
        match byte {
            b'&' => out.extend_from_slice(b"&amp;"),
            b'<' => out.extend_from_slice(b"&lt;"),
            b'>' => out.extend_from_slice(b"&gt;"),
            b'"' => out.extend_from_slice(b"&#34;"),
            b'\'' => out.extend_from_slice(b"&#39;"),
            _ => out.push(byte),
        }
    }
    out
}

pub fn is_header_value(value: &[u8]) -> bool {
    !value.iter().any(|b| matches!(b, b'\r' | b'\n' | 0))
}

pub fn is_contained_path(path: &[u8]) -> bool {
    !path.iter().any(|b| matches!(b, b'\\' | 0)) && !path.windows(2).any(|pair| pair == b"..")
}

pub fn may_proceed(only_reads: bool, token_matches: bool, is_exempt: bool) -> bool {
    only_reads || token_matches || is_exempt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes() {
        assert_eq!(escape_bytes(b"<a b=\"'&"), b"&lt;a b=&#34;&#39;&amp;");
    }

    #[test]
    fn refuses_header_splits_and_climbs() {
        assert!(is_header_value(b"/posts") && !is_header_value(b"a\r\nb") && !is_header_value(b"a\0"));
        assert!(is_contained_path(b"/css/app.css") && !is_contained_path(b"/../x") && !is_contained_path(b"a\\b"));
    }

    #[test]
    fn gates_changes() {
        assert!(may_proceed(true, false, false) && may_proceed(false, true, false) && !may_proceed(false, false, false));
    }
}
