//! A response, and the bytes that it is sent as.

use crate::Pairs;
use crate::encoding::push_escaped;
use crate::parse::{is_control, is_token};
use coil_html::Html;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Pairs,
    pub body: Vec<u8>,
}

impl Response {
    fn of(kind: &str, body: Vec<u8>) -> Response {
        Response::status(200).with_header("content-type", kind).with_body(body)
    }

    pub fn html(page: Html) -> Response {
        Response::of("text/html; charset=utf-8", page.into_string().into_bytes())
    }

    pub fn text(text: &str) -> Response {
        Response::of("text/plain; charset=utf-8", text.as_bytes().to_vec())
    }

    /// Sends text that is already JSON.
    pub fn json(json: String) -> Response {
        Response::of("application/json", json.into_bytes())
    }

    /// Sends the browser to another page, which it gets by `GET`.
    ///
    /// Check an address that a visitor can choose, since it may be another site's.
    pub fn redirect(to: &str) -> Response {
        Response::status(303).with_header("location", &encode_location(to))
    }

    /// A response with no body.
    pub fn status(code: u16) -> Response {
        Response { status: code, headers: Vec::new(), body: Vec::new() }
    }

    pub fn with_status(mut self, code: u16) -> Response {
        self.status = code;
        self
    }

    pub fn with_body(mut self, body: Vec<u8>) -> Response {
        self.body = body;
        self
    }

    /// Sets a header, in place of any other with its name. Only `set-cookie` can be there more than once.
    pub fn with_header(mut self, name: &str, value: &str) -> Response {
        let name = name.to_ascii_lowercase();
        if name != "set-cookie" {
            self.headers.retain(|header| header.0 != name);
        }
        self.headers.push((name, value.to_string()));
        self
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

    /// Sets a cookie for the whole site, which scripts can't read and other sites' forms don't send. It lasts
    /// `max_age` seconds, so 0 deletes it.
    ///
    /// What a cookie can't hold is percent-encoded, and `Request::cookie` decodes that.
    pub fn set_cookie(self, name: &str, value: &str, max_age: u64) -> Response {
        let mut text = String::new();
        for byte in name.bytes() {
            if is_token(byte) && byte != b'%' {
                text.push(char::from(byte));
            } else {
                push_escaped(&mut text, byte);
            }
        }
        text.push('=');
        for byte in value.bytes() {
            if byte.is_ascii_graphic() && !b"\",;\\%".contains(&byte) {
                text.push(char::from(byte));
            } else {
                push_escaped(&mut text, byte);
            }
        }
        text.push_str(&format!("; Max-Age={max_age}; Path=/; HttpOnly; SameSite=Lax"));
        self.with_header("set-cookie", &text)
    }

    /// The body as text, for tests.
    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }

    /// Whether it can go out as it is. If not, `write_response` sends an error in its place.
    pub fn is_sendable(&self) -> bool {
        if self.status < 200 || self.status > 599 {
            return false;
        }
        for (name, value) in &self.headers {
            if name.is_empty() || !name.bytes().all(is_token) || value.bytes().any(is_control) {
                return false;
            }
            if !coil_kernel::is_header_value(value.as_bytes()) {
                return false;
            }
        }
        true
    }
}

/// Encodes what an address can't have, such as a space, a line's end or an `é`. It keeps the escapes that are there.
fn encode_location(to: &str) -> String {
    let mut out = String::with_capacity(to.len());
    for byte in to.bytes() {
        if byte.is_ascii_graphic() && !b"\"<>\\^`{|}".contains(&byte) {
            out.push(char::from(byte));
        } else {
            push_escaped(&mut out, byte);
        }
    }
    out
}

/// The words for a status.
pub fn reason(code: u16) -> &'static str {
    match code {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        206 => "Partial Content",
        301 => "Moved Permanently",
        302 => "Found",
        303 => "See Other",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        410 => "Gone",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        419 => "Page Expired",
        422 => "Unprocessable Content",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        505 => "HTTP Version Not Supported",
        _ => "Status",
    }
}

/// Whether the writer decides the header itself, so that a response can't claim a wrong length.
fn is_ours(name: &str) -> bool {
    name.eq_ignore_ascii_case("content-length")
        || name.eq_ignore_ascii_case("transfer-encoding")
        || name.eq_ignore_ascii_case("connection")
}

/// The bytes to send. With `head_only`, the body is left out but its length is still given, as `HEAD` asks.
///
/// If a header has a CR, an LF or another control character, this sends a plain 500 in place of the whole response.
pub fn write_response(response: &Response, head_only: bool, keep_alive: bool) -> Vec<u8> {
    if response.is_sendable() {
        return write_checked(response, head_only, keep_alive);
    }
    let error = Response::text("Internal Server Error").with_status(500);
    write_checked(&error, head_only, keep_alive)
}

fn write_checked(response: &Response, head_only: bool, keep_alive: bool) -> Vec<u8> {
    let mut head = format!("HTTP/1.1 {} {}\r\n", response.status, reason(response.status));
    for (name, value) in &response.headers {
        if is_ours(name) {
            continue;
        }
        head.push_str(name);
        head.push_str(": ");
        head.push_str(value);
        head.push_str("\r\n");
    }
    let has_body = response.status != 204 && response.status != 304;
    if has_body {
        head.push_str(&format!("content-length: {}\r\n", response.body.len()));
    }
    head.push_str(if keep_alive { "connection: keep-alive\r\n\r\n" } else { "connection: close\r\n\r\n" });

    let mut bytes = head.into_bytes();
    if has_body && !head_only {
        bytes.extend_from_slice(&response.body);
    }
    bytes
}

#[cfg(all(test, not(feature = "rattle")))]
mod tests {
    use super::*;
    use crate::{Method, Request};

    fn sent(response: &Response) -> String {
        String::from_utf8(write_response(response, false, true)).unwrap()
    }

    #[test]
    fn writes_a_page() {
        let text = sent(&Response::html(Html::text("a<b")));
        let expected = "HTTP/1.1 200 OK\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: 6\r\n\
                        connection: keep-alive\r\n\r\na&lt;b";
        assert_eq!(text, expected);
    }

    #[test]
    fn leaves_out_the_body_for_head_and_for_some_statuses() {
        let response = Response::text("hello");
        let text = String::from_utf8(write_response(&response, true, false)).unwrap();
        assert!(text.ends_with("content-length: 5\r\nconnection: close\r\n\r\n"));
        for code in [204, 304] {
            let text = sent(&response.clone().with_status(code));
            assert!(!text.contains("content-length"), "{text}");
            assert!(text.ends_with("\r\n\r\n"));
        }
    }

    #[test]
    fn refuses_split_headers() {
        let cases = [("x", "a\r\nb: c"), ("x", "a\nb"), ("x", "\0"), ("x\r\ny", "a"), ("x y", "a"), ("", "a"), ("x:", "")];
        for (name, value) in cases {
            let bad = Response::text("secret").with_header(name, value);
            assert!(!bad.is_sendable());
            let text = sent(&bad);
            assert!(text.starts_with("HTTP/1.1 500 "), "{text}");
            assert!(!text.contains("secret"));
        }
        // A status of 1xx would leave the client waiting for another response.
        for code in [0, 100, 199, 600, 65535] {
            assert!(sent(&Response::status(code)).starts_with("HTTP/1.1 500 "));
        }
    }

    #[test]
    fn decides_the_length_itself() {
        let lying = Response::text("abc")
            .with_header("Content-Length", "99")
            .with_header("Transfer-Encoding", "chunked")
            .with_header("Connection", "upgrade");
        let text = sent(&lying);
        assert!(text.contains("content-length: 3\r\n"));
        assert!(!text.contains("99") && !text.contains("chunked") && !text.contains("upgrade"));
    }

    #[test]
    fn redirects_safely() {
        let response = Response::redirect("/a?b=%20c&d=é f\r\nx: y");
        assert_eq!(response.status, 303);
        assert_eq!(response.header("Location"), Some("/a?b=%20c&d=%C3%A9%20f%0D%0Ax:%20y"));
        assert!(response.is_sendable());
        // A browser reads `/\` as `//`.
        assert_eq!(Response::redirect("/\\evil.example").header("location"), Some("/%5Cevil.example"));
    }

    #[test]
    fn replaces_headers_but_adds_cookies() {
        let response = Response::status(200)
            .with_header("X-A", "1")
            .with_header("x-a", "2")
            .set_cookie("a", "1", 60)
            .set_cookie("b", "2", 0);
        assert_eq!(response.headers.len(), 3);
        assert_eq!(response.header("x-a"), Some("2"));
        let text = sent(&response);
        assert!(text.contains("set-cookie: a=1; Max-Age=60; Path=/; HttpOnly; SameSite=Lax\r\n"));
        assert!(text.contains("set-cookie: b=2; Max-Age=0; Path=/; HttpOnly; SameSite=Lax\r\n"));
    }

    #[test]
    fn cookies_come_back_as_they_were() {
        for value in ["", "abc", "a+b/c==.d", "a;b, c\"d\\e%41", "é🦀\r\nx: y\0"] {
            let response = Response::status(200).set_cookie("name", value, 1);
            assert!(response.is_sendable());
            let text = response.header("set-cookie").unwrap();
            let pair = text.split_once(';').unwrap().0;
            let request = Request::new(Method::Get, "/").with_header("cookie", pair);
            assert_eq!(request.cookie("name").as_deref(), Some(value));
        }
        let odd = Response::status(200).set_cookie("a=b; c", "d", 1);
        assert!(odd.header("set-cookie").unwrap().starts_with("a%3Db%3B%20c=d; Max-Age"));
    }
}
