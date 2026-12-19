//! Needs the app's database, migrated.

#[allow(dead_code)]
#[path = "../src/main.rs"]
mod app;
// The app's code says `crate::views` and so on, and here the crate is this test.
use app::*;

use coil::{App, Method, Request, Response};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const PASSWORD: &str = "correct horse";

/// Text that no other test or run has used.
fn unique(prefix: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_micros() as u64;
    format!("{prefix}-{now:x}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

fn header<'a>(reply: &'a Response, name: &str) -> Option<&'a str> {
    reply.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_ref())
}

/// A browser: it keeps its cookie, and sends the token of the last page.
#[derive(Default)]
struct Visitor {
    cookie: String,
    token: String,
}

impl Visitor {
    fn new() -> Visitor {
        let mut visitor = Visitor::default();
        visitor.get("/login");
        visitor
    }

    fn registered(name: &str) -> (Visitor, String) {
        let mut visitor = Visitor::new();
        let email = format!("{}@example.com", unique(name));
        let (status, _) = visitor.post("/register", &[("name", name), ("email", &email), ("password", PASSWORD)]);
        assert!(status == 302 || status == 303, "{status}");
        (visitor, email)
    }

    fn send(&mut self, request: Request) -> (u16, String, String) {
        let reply = App::new(routes()).handle(request.with_header("cookie", &self.cookie));
        if let Some(cookie) = header(&reply, "set-cookie") {
            self.cookie = String::from(cookie.split(';').next().unwrap());
        }
        let location = String::from(header(&reply, "location").unwrap_or(""));
        let body = String::from_utf8(reply.body).unwrap();
        if let Some((_, rest)) = body.split_once("name=\"_token\" value=\"") {
            self.token = String::from(rest.split('"').next().unwrap());
        }
        (reply.status, body, location)
    }

    fn get(&mut self, path: &str) -> (u16, String) {
        let (status, body, location) = self.send(Request::new(Method::Get, path));
        (status, if body.is_empty() { location } else { body })
    }

    fn post(&mut self, path: &str, fields: &[(&str, &str)]) -> (u16, String) {
        let token = self.token.clone();
        let mut form = vec![("_token", token.as_str())];
        form.extend_from_slice(fields);
        let (status, body, location) = self.send(Request::new(Method::Post, path).with_form(&form));
        // A login changes the token, as a browser sees on its next page.
        if status < 400 {
            self.send(Request::new(Method::Get, "/links"));
        }
        (status, if status < 400 { location } else { body })
    }

    fn add(&mut self, url: &str, code: &str) -> (u16, String) {
        self.post("/links", &[("url", url), ("code", code)])
    }
}

fn is_redirect(status: u16) -> bool {
    status == 302 || status == 303
}

/// The path that deletes a link, from the row of the list that has its code.
fn delete_path(page: &str, code: &str) -> String {
    let (_, row) = page.split_once(&format!("/go/{code}\"")).unwrap();
    let (_, path) = row.split_once("action=\"").unwrap();
    String::from(path.split('"').next().unwrap())
}

#[test]
fn registers_logs_out_and_logs_in_whatever_the_case() {
    let (mut ada, email) = Visitor::registered("Ada");
    assert_eq!(ada.get("/links").0, 200);
    assert!(is_redirect(ada.post("/logout", &[]).0));
    assert_eq!(ada.get("/links"), (303, String::from("/login")));

    ada.get("/login");
    assert_eq!(ada.post("/login", &[("email", &email), ("password", "wrong password")]).0, 422);
    assert_eq!(ada.post("/login", &[("email", ""), ("password", "")]).0, 422);
    assert_eq!(ada.post("/login", &[("email", "a\0b@example.com"), ("password", PASSWORD)]).0, 422);
    assert_eq!(ada.get("/links").0, 303);
    let (status, _) = ada.post("/login", &[("email", &email.to_uppercase()), ("password", PASSWORD)]);
    assert!(is_redirect(status));
    assert_eq!(ada.get("/links").0, 200);
}

#[test]
fn refuses_bad_registrations() {
    let (_, taken) = Visitor::registered("Ada");
    let free = format!("{}@example.com", unique("free"));
    let long = format!("{}@example.com", "a".repeat(5_000));
    let mut visitor = Visitor::new();
    for (name, email, password) in [
        ("", free.as_str(), PASSWORD),
        ("A\0", &free, PASSWORD),
        ("Ada", "", PASSWORD),
        ("Ada", "not an email", PASSWORD),
        ("Ada", &long, PASSWORD),
        ("Ada", &taken, PASSWORD),
        ("Ada", &taken.to_uppercase(), PASSWORD),
        ("Ada", &free, ""),
        ("Ada", &free, "123456789"),
    ] {
        let (status, page) = visitor.post("/register", &[("name", name), ("email", email), ("password", password)]);
        assert_eq!(status, 422, "{name:?} {email:?} {password:?}");
        assert!(page.contains("class=\"wrong\""));
        assert_eq!(visitor.get("/links").0, 303);
    }
    let (status, _) = visitor.post("/register", &[("name", "Ada"), ("email", &free), ("password", "1234567890")]);
    assert!(is_redirect(status));
}

#[test]
fn needs_a_login_and_a_token() {
    let mut visitor = Visitor::new();
    assert_eq!(visitor.get("/links"), (303, String::from("/login")));
    let code = unique("c");
    assert_eq!(visitor.add("https://example.com", &code), (303, String::from("/login")));
    assert_eq!(visitor.get(&format!("/go/{code}")).0, 404);
    assert_eq!(visitor.post("/links/1/delete", &[]), (303, String::from("/login")));

    let (mut ada, _) = Visitor::registered("Ada");
    ada.token = String::from("wrong");
    assert!(ada.add("https://example.com", &code).0 >= 400);
    assert_eq!(visitor.get(&format!("/go/{code}")).0, 404);
}

#[test]
fn lists_only_the_persons_own_links() {
    let (mut ada, _) = Visitor::registered("Ada");
    let (mut bob, _) = Visitor::registered("Bob");
    let code = unique("c");
    assert_eq!(ada.add("https://example.com/?a=1&b=<script>", &code), (303, String::from("/links")));
    let (_, page) = ada.get("/links");
    assert!(page.contains(&code) && page.contains("https://example.com/?a=1&amp;b=&lt;script&gt;"), "{page}");
    assert!(!bob.get("/links").1.contains(&code));

    let (status, page) = bob.add("https://example.org", &code);
    assert_eq!(status, 422);
    assert!(page.contains("That code is taken."));
    assert!(!page.contains("example.com/?a=1"));

    let path = delete_path(&ada.get("/links").1, &code);
    assert_eq!(bob.post(&path, &[]).0, 404);
    assert!(ada.get("/links").1.contains(&code));
    assert!(is_redirect(ada.post(&path, &[]).0));
    assert!(!ada.get("/links").1.contains(&code));
    assert_eq!(bob.get(&format!("/go/{code}")).0, 404);
    assert_eq!(ada.post(&path, &[]).0, 404);
    assert_eq!(ada.post("/links/99999999999999999999/delete", &[]).0, 404);
}

#[test]
fn refuses_bad_links() {
    let (mut ada, _) = Visitor::registered("Ada");
    let long = |length: usize| format!("https://e.com/{}", "é".repeat(length - 14));
    for url in ["", "example.com", "ftp://example.com", "javascript:alert(1)", "//example.com", " x https://e.com",
        "https://e.com/\r\nSet-Cookie: a=b", "https://e.com/\0", &long(2_001)]
    {
        let code = unique("c");
        let (status, page) = ada.add(url, &code);
        assert_eq!(status, 422, "{url:?}");
        assert!(page.contains("class=\"wrong\""));
        assert_eq!(ada.get(&format!("/go/{code}")).0, 404);
    }
    for code in ["", "ab", &"a".repeat(31), "Abc", "a b", "a_b", "abç", "a/b", "abc\0", "ab\ncd"] {
        let (status, page) = ada.add("https://example.com", code);
        assert_eq!(status, 422, "{code:?}");
        assert!(page.contains("class=\"wrong\""));
    }
    let code = format!("{:-<30}", unique("c"));
    assert_eq!(ada.add(&long(2_000), &code).0, 303);
    assert!(is_redirect(ada.get(&format!("/go/{code}")).0));
}

#[test]
fn follows_and_counts_every_time() {
    let (mut ada, _) = Visitor::registered("Ada");
    let code = unique("c");
    let url = "https://example.com/a?b=c&d=%20e#f";
    ada.add(url, &code);
    let path = format!("/go/{code}");
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for _ in 0..25 {
                    let (status, location) = Visitor::default().get(&path);
                    assert!(is_redirect(status), "{status}");
                    assert_eq!(location, url);
                }
            });
        }
    });
    assert!(ada.get("/links").1.contains("<td class=\"count\">200</td>"));
    for missing in ["/go/no-such-code-here", "/go/A", "/go/%00%00%00", "/go/%ff%ff%ff"] {
        let status = ada.get(missing).0;
        assert!(status == 404 || status == 400, "{missing} {status}");
    }
}
