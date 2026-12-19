//! Reads the head of a request: its first line and its headers.
//!
//! It is stricter than HTTP asks for. Each rule below closes a way for a proxy and this server to disagree on where a
//! request ends, which is how requests are smuggled.

use crate::encoding::{decode_path, parse_pairs};
use crate::{Method, Pairs, Request};

/// The most bytes in a head, with its empty line.
pub const MAX_HEAD: usize = 16 * 1024;
/// The most headers in a request.
pub const MAX_HEADERS: usize = 100;
/// The most bytes in a body.
pub const MAX_BODY: usize = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Head {
    /// The head isn't complete yet.
    Partial,
    /// The body is the `body_len` bytes after the first `head_len`. The request's `body` and `peer` are still empty.
    ///
    /// An HTTP/1.0 request has the header `connection: close`, whatever it said.
    Done { request: Request, head_len: usize, body_len: usize },
    /// The status to answer with. Then close the connection, since nobody knows where the next request starts.
    Bad(u16),
}

/// Reads as much of `bytes` as is a head. They may go on with a body and with other requests.
pub fn parse_head(bytes: &[u8]) -> Head {
    match read_lines(bytes) {
        Err(code) => Head::Bad(code),
        Ok(None) => Head::Partial,
        Ok(Some((lines, head_len))) => match read_request(&lines) {
            Err(code) => Head::Bad(code),
            Ok((request, body_len)) => Head::Done { request, head_len, body_len },
        },
    }
}

type Lines<'a> = Vec<&'a [u8]>;

/// Splits the head into lines without their CR LF, and gives its length. It is `None` if the empty line at the end
/// hasn't come.
fn read_lines(bytes: &[u8]) -> Result<Option<(Lines<'_>, usize)>, u16> {
    let mut lines: Lines<'_> = Vec::new();
    let mut start: usize = 0;
    let mut after_cr = false;
    for (at, &byte) in bytes.iter().enumerate() {
        if at >= MAX_HEAD {
            return Err(431);
        }
        if after_cr != (byte == b'\n') {
            return Err(400); // A CR or an LF alone.
        }
        after_cr = byte == b'\r';
        if byte != b'\n' {
            if byte != b'\r' && is_control(byte) {
                return Err(400);
            }
            continue;
        }

        let line = bytes.get(start..at.saturating_sub(1)).unwrap_or(&[]);
        start = at.saturating_add(1);
        if line.is_empty() {
            // An empty line before the first one isn't a request.
            return if lines.is_empty() { Err(400) } else { Ok(Some((lines, start))) };
        }
        // The first line isn't a header.
        if lines.len() > MAX_HEADERS {
            return Err(431);
        }
        lines.push(line);
    }
    Ok(None)
}

/// Any control character but a tab.
pub(crate) fn is_control(byte: u8) -> bool {
    (byte < b' ' && byte != b'\t') || byte == 0x7f
}

fn read_request(lines: &[&[u8]]) -> Result<(Request, usize), u16> {
    let (first, rest) = lines.split_first().ok_or(400u16)?;
    let (method, target, is_old) = read_first_line(first)?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = decode_path(path).ok_or(400u16)?;

    let mut headers: Pairs = Vec::new();
    for line in rest {
        headers.push(read_header(line)?);
    }
    let body_len = body_length(&headers)?;
    check_host(&headers, is_old)?;
    if is_old {
        headers.retain(|header| header.0 != "connection");
        headers.push(("connection".to_string(), "close".to_string()));
    }

    let request = Request {
        method,
        path,
        query: parse_pairs(query),
        headers,
        params: Vec::new(),
        body: Vec::new(),
        peer: String::new(),
    };
    Ok((request, body_len))
}

/// Gives the method, the target and whether it is HTTP/1.0.
fn read_first_line(line: &[u8]) -> Result<(Method, &str, bool), u16> {
    for &byte in line {
        if byte != b' ' && !byte.is_ascii_graphic() {
            return Err(400);
        }
    }
    let line = std::str::from_utf8(line).map_err(|_| 400u16)?;
    let (method, rest) = line.split_once(' ').ok_or(400u16)?;
    let (target, version) = rest.split_once(' ').ok_or(400u16)?;

    if method.is_empty() || !method.bytes().all(is_token) {
        return Err(400);
    }
    if !target.starts_with('/') || target.contains('#') {
        return Err(400);
    }
    // A third space would be in the version.
    let is_old = match version {
        "HTTP/1.1" => false,
        "HTTP/1.0" => true,
        _ => return Err(if is_version(version) { 505 } else { 400 }),
    };
    let method = Method::parse(method).ok_or(501u16)?;
    Ok((method, target, is_old))
}

fn is_version(text: &str) -> bool {
    let Some(number) = text.strip_prefix("HTTP/") else {
        return false;
    };
    match number.split_once('.') {
        Some((major, minor)) => is_digit(major) && is_digit(minor),
        None => is_digit(number),
    }
}

fn is_digit(text: &str) -> bool {
    text.len() == 1 && is_digits(text)
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Whether a method's or a header's name can have it.
pub(crate) fn is_token(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}

/// Reads `Name: value`. A name is a token, so this refuses a space before the colon, and one at the line's start, which
/// once meant that the line goes on with the last one.
fn read_header(line: &[u8]) -> Result<(String, String), u16> {
    let colon = line.iter().position(|&byte| byte == b':').ok_or(400u16)?;
    let name = line.get(..colon).unwrap_or(&[]);
    let value = line.get(colon.saturating_add(1)..).unwrap_or(&[]);
    if name.is_empty() || !name.iter().all(|&byte| is_token(byte)) {
        return Err(400);
    }
    let name = String::from_utf8_lossy(name).to_ascii_lowercase();
    // Old clients send bytes that aren't UTF-8, such as in a referrer. They become U+FFFD.
    let value = String::from_utf8_lossy(value).into_owned();
    let value = value.trim_matches(|c: char| c == ' ' || c == '\t');
    Ok((name, value.to_string()))
}

/// The body's length, or the status to refuse it with.
fn body_length(headers: &[(String, String)]) -> Result<usize, u16> {
    let mut seen: Option<&str> = None;
    for (name, value) in headers {
        if name.as_str() == "transfer-encoding" {
            return Err(501);
        }
        if name.as_str() != "content-length" {
            continue;
        }
        if !is_digits(value) {
            return Err(400);
        }
        if seen.is_some_and(|other| other != value.as_str()) {
            return Err(400);
        }
        seen = Some(value.as_str());
    }
    let Some(text) = seen else {
        return Ok(0);
    };
    // Digits that don't parse are a number that doesn't fit.
    match text.parse::<usize>() {
        Ok(length) if length <= MAX_BODY => Ok(length),
        _ => Err(413),
    }
}

/// HTTP/1.1 asks for exactly one `Host`.
fn check_host(headers: &[(String, String)], is_old: bool) -> Result<(), u16> {
    let mut count = 0usize;
    for (name, _) in headers {
        if name.as_str() == "host" {
            count = count.saturating_add(1);
        }
    }
    if count == 1 || (count == 0 && is_old) { Ok(()) } else { Err(400) }
}
