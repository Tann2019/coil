#[allow(dead_code)]
#[path = "../src/main.rs"]
mod app;
// The app's code says `crate::views` and so on, and here the crate is this test.
use app::*;

use coil::{App, Method, Request};

#[test]
fn shows_the_home_page() {
    let reply = App::new(routes()).handle(Request::new(Method::Get, "/"));
    assert_eq!(reply.status, 200);
    assert!(String::from_utf8_lossy(&reply.body).contains("Links is running"));
}

#[test]
fn has_no_other_page() {
    let reply = App::new(routes()).handle(Request::new(Method::Get, "/missing"));
    assert_eq!(reply.status, 404);
}
