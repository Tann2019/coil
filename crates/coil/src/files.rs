//! Static files from the app's `public/`.

use coil_http::{Method, Request, Response, encode_pairs, encode_path};
use std::fs;
use std::time::UNIX_EPOCH;

/// The file that a request asks for, if there is one.
///
/// Only a name with a dot in it is looked up, so most requests for a page don't touch the disk.
pub(crate) fn find(folder: &str, request: &Request) -> Option<Response> {
    if request.method != Method::Get && request.method != Method::Head {
        return None;
    }
    let name = safe_name(&request.path)?;
    let path = format!("{folder}/{name}");
    let about = fs::metadata(&path).ok()?;
    if !about.is_file() {
        return None;
    }

    let nanos = match about.modified() {
        Ok(time) => time.duration_since(UNIX_EPOCH).map_or(0, |passed| passed.as_nanos()),
        Err(_) => 0,
    };
    let tag = format!("W/\"{:x}-{:x}\"", about.len(), nanos);
    if has_tag(request, &tag) {
        return Some(tagged(Response::status(304), &tag));
    }
    let body = fs::read(&path).ok()?;
    let response = Response::status(200).with_header("content-type", content_type(name)).with_body(body);
    Some(tagged(response, &tag))
}

/// `no-cache` lets a browser keep the file, and ask each time whether it changed.
fn tagged(response: Response, tag: &str) -> Response {
    response.with_header("etag", tag).with_header("cache-control", "no-cache")
}

fn has_tag(request: &Request, tag: &str) -> bool {
    let Some(given) = request.header("if-none-match") else {
        return false;
    };
    given.split(',').any(|one| one.trim() == tag)
}

/// The path inside the folder, if it surely stays there. It has no `..` anywhere, no empty segment, none that starts with a dot, no
/// backslash, no colon and no control character.
fn safe_name(path: &str) -> Option<&str> {
    if !coil_kernel::is_contained_path(path.as_bytes()) {
        return None;
    }
    let name = path.strip_prefix('/')?;
    let mut last = "";
    for segment in name.split('/') {
        if segment.is_empty() || segment.starts_with('.') {
            return None;
        }
        if segment.contains(|c: char| c == '\\' || c == ':' || c.is_control()) {
            return None;
        }
        last = segment;
    }
    if last.contains('.') { Some(name) } else { None }
}

fn content_type(name: &str) -> &'static str {
    let extension = name.rsplit_once('.').map_or("", |parts| parts.1).to_ascii_lowercase();
    match extension.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "txt" | "md" => "text/plain; charset=utf-8",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "pdf" => "application/pdf",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

/// The path and query of a request, encoded again.
pub(crate) fn address_of(request: &Request) -> String {
    let mut address = encode_path(&request.path);
    if !request.query.is_empty() {
        address.push('?');
        address.push_str(&encode_pairs(&request.query));
    }
    address
}

#[cfg(all(test, not(feature = "rattle")))]
mod tests {
    use super::*;

    #[test]
    fn refuses_paths_that_could_leave_the_folder() {
        for good in ["/app.css", "/img/a.b/c.png", "/a b.txt", "/é.txt"] {
            assert_eq!(safe_name(good), good.strip_prefix('/'));
        }
        for bad in [
            "", "/", "app.css", "/app", "//app.css", "/../a.css", "/a/../b.css", "/a/./b.css", "/./a.css", "/..", "/a/..", "/.env",
            "/.git/config.txt", "/a/.b.css", "/..\\a.css", "/a\\..\\b.css", "/a\0.css", "/a\n.css", "/c:a.css", "/a.css/", "/a..b.txt", "/.../a.css",
        ] {
            assert_eq!(safe_name(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn knows_types_by_the_last_extension() {
        assert_eq!(content_type("a/app.CSS"), "text/css; charset=utf-8");
        assert_eq!(content_type("a.css.exe"), "application/octet-stream");
        assert_eq!(content_type("a.png"), "image/png");
    }

    #[test]
    fn writes_an_address_that_reads_back() {
        let request = Request::new(Method::Get, "/a%20b?c=d%26e&f=%C3%A9");
        assert_eq!(address_of(&request), "/a%20b?c=d%26e&f=%C3%A9");
        assert_eq!(address_of(&Request::new(Method::Get, "/")), "/");
    }
}
