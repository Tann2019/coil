//! A parsed request.

use crate::encoding::{decode_lossy, encode_component, parse_pairs};
use crate::{Method, Pairs};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    /// Decoded. It starts with a slash, and has no query and no control characters.
    pub path: String,
    pub query: Pairs,
    /// The names are in lowercase.
    pub headers: Pairs,
    /// What the route's `{name}` segments matched.
    pub params: Pairs,
    pub body: Vec<u8>,
    /// The client's address, or the proxy's if there is one.
    pub peer: String,
}

/// The value of the first pair with this name.
pub(crate) fn find<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    for (key, value) in pairs {
        if key.as_str() == name {
            return Some(value.as_str());
        }
    }
    None
}

impl Request {
    /// A request for tests. The path may have a query, as in `/posts?page=2`.
    pub fn new(method: Method, path: &str) -> Request {
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        Request {
            method,
            path: decode_lossy(path, false),
            query: parse_pairs(query),
            headers: Vec::new(),
            params: Vec::new(),
            body: Vec::new(),
            peer: String::new(),
        }
    }

    /// Adds a header, for tests.
    pub fn with_header(mut self, name: &str, value: &str) -> Request {
        self.headers.push((name.to_ascii_lowercase(), value.to_string()));
        self
    }

    /// Makes this the body of a form, for tests.
    pub fn with_form(mut self, fields: &[(&str, &str)]) -> Request {
        let mut body = String::new();
        for (name, value) in fields {
            if !body.is_empty() {
                body.push('&');
            }
            body.push_str(&encode_component(name));
            body.push('=');
            body.push_str(&encode_component(value));
        }
        self.body = body.into_bytes();
        self.with_header("content-type", "application/x-www-form-urlencoded")
    }

    /// The first header with this name, in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        for (key, value) in &self.headers {
            if key.eq_ignore_ascii_case(name) {
                return Some(value.as_str());
            }
        }
        None
    }

    /// The first cookie with this name, with its percent escapes decoded.
    pub fn cookie(&self, name: &str) -> Option<String> {
        for (key, value) in &self.headers {
            if key.as_str() != "cookie" {
                continue;
            }
            for part in value.split(';') {
                if let Some((key, value)) = part.split_once('=') {
                    if key.trim() == name {
                        return Some(decode_lossy(unquoted(value.trim()), false));
                    }
                }
            }
        }
        None
    }

    /// What the route's `{name}` matched.
    pub fn param(&self, name: &str) -> Option<&str> {
        find(&self.params, name)
    }

    pub fn query(&self, name: &str) -> Option<&str> {
        find(&self.query, name)
    }

    /// The fields of a form's body, at most 200. A body of another type has none.
    pub fn form(&self) -> Pairs {
        if !self.is_form() {
            return Vec::new();
        }
        // A form is ASCII, so a byte that isn't UTF-8 is from a broken client.
        parse_pairs(&String::from_utf8_lossy(&self.body))
    }

    fn is_form(&self) -> bool {
        match self.header("content-type") {
            None => true,
            Some(value) => {
                let kind = value.split_once(';').map_or(value, |parts| parts.0);
                kind.trim().eq_ignore_ascii_case("application/x-www-form-urlencoded")
            }
        }
    }

    /// A field of the form, or else of the query.
    pub fn input(&self, name: &str) -> Option<String> {
        if let Some(value) = find(&self.form(), name) {
            return Some(value.to_string());
        }
        self.query(name).map(|value| value.to_string())
    }
}

/// Drops the quotes that a cookie's value may have.
fn unquoted(value: &str) -> &str {
    value.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).unwrap_or(value)
}

#[cfg(all(test, not(feature = "rattle")))]
mod tests {
    use super::*;

    #[test]
    fn reads_the_query_of_a_test_request() {
        let request = Request::new(Method::Get, "/a%20b+c?x=1+2&y&x=3");
        assert_eq!(request.path, "/a b+c");
        assert_eq!(request.query("x"), Some("1 2"));
        assert_eq!(request.query("y"), Some(""));
        assert_eq!(request.query("z"), None);
    }

    #[test]
    fn finds_headers_in_any_case() {
        let request = Request::new(Method::Get, "/").with_header("X-One", "1").with_header("x-one", "2");
        assert_eq!(request.header("X-ONE"), Some("1"));
        assert_eq!(request.header("x-two"), None);
    }

    #[test]
    fn reads_cookies() {
        let request = Request::new(Method::Get, "/")
            .with_header("cookie", "a=1; b=x=y==;c=\"q\"; bad; =v; d=%C3%A9%; a=2")
            .with_header("cookie", "e=5");
        assert_eq!(request.cookie("a").as_deref(), Some("1"));
        assert_eq!(request.cookie("b").as_deref(), Some("x=y=="));
        assert_eq!(request.cookie("c").as_deref(), Some("q"));
        assert_eq!(request.cookie("d").as_deref(), Some("é%"));
        assert_eq!(request.cookie("e").as_deref(), Some("5"));
        assert_eq!(request.cookie("bad"), None);
        assert_eq!(request.cookie("A"), None);
        let quote = Request::new(Method::Get, "/").with_header("cookie", "a=\"; b=+/");
        assert_eq!(quote.cookie("a").as_deref(), Some("\""));
        assert_eq!(quote.cookie("b").as_deref(), Some("+/"));
    }

    #[test]
    fn reads_forms_before_the_query() {
        let request = Request::new(Method::Post, "/?a=query&b=2").with_form(&[("a", "é & =+"), ("c", "")]);
        assert_eq!(request.input("a").as_deref(), Some("é & =+"));
        assert_eq!(request.input("b").as_deref(), Some("2"));
        assert_eq!(request.input("c").as_deref(), Some(""));
        assert_eq!(request.input("d"), None);
    }

    #[test]
    fn reads_a_form_only_from_its_content_type() {
        let mut request = Request::new(Method::Post, "/");
        request.body = b"a=1".to_vec();
        assert_eq!(request.input("a").as_deref(), Some("1"));
        let typed = request.clone().with_header("content-type", "Application/X-WWW-Form-Urlencoded ; charset=UTF-8");
        assert_eq!(typed.input("a").as_deref(), Some("1"));
        let json = request.with_header("content-type", "application/json");
        assert_eq!(json.form(), Vec::new());
    }

    #[test]
    fn a_form_of_any_bytes_is_safe() {
        let mut request = Request::new(Method::Post, "/");
        request.body = (0..=255).collect();
        assert!(!request.form().is_empty());
        request.body = b"&a=1".repeat(5000);
        assert_eq!(request.form().len(), 200);
    }
}
