//! Addresses for links.

/// An address that is safe in `href`, `src` or `action`, for `{{ url(..) }}` in a view.
///
/// Escaping isn't enough there, since `javascript:` needs no special character. Only http, https and mailto pass, and
/// addresses without a scheme. Others become `#`. The caller still has to escape the result.
pub fn safe_url(address: &str) -> String {
    let address = address.trim();
    // A browser drops tabs and line ends, so `java\tscript:` would work.
    let is_allowed = !address.chars().any(char::is_control)
        && match scheme(address) {
            None => true,
            Some(name) => ["http", "https", "mailto"].iter().any(|good| name.eq_ignore_ascii_case(good)),
        };
    String::from(if is_allowed { address } else { "#" })
}

/// What is before the first colon, if no `/`, `?` or `#` comes earlier.
fn scheme(address: &str) -> Option<&str> {
    let (before, _) = address.split_once(':')?;
    if before.contains(|c: char| c == '/' || c == '?' || c == '#') { None } else { Some(before) }
}

#[cfg(all(test, not(feature = "rattle")))]
mod tests {
    use super::*;

    #[test]
    fn lets_only_plain_addresses_through() {
        for good in ["/a", "a/b:c", "?a=b:c", "#x", "", "https://a.example/?b", "HTTP://a", "mailto:a@b.example", "//a.example"] {
            assert_eq!(safe_url(good), good);
        }
        let bad = [
            "javascript:alert(1)", " JavaScript:alert(1)", "java\tscript:alert(1)", "\u{1}javascript:alert(1)", "java\nscript:x",
            "data:text/html,x", "vbscript:x", "file:///etc/passwd", ":x", "javascript&colon;:x",
        ];
        for address in bad {
            assert_eq!(safe_url(address), "#", "{address:?}");
        }
    }
}
