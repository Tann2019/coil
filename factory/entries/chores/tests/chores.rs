//! Needs the database, migrated. Tests share it, so each looks only at the chores it added, and removes them.

#[allow(dead_code)]
#[path = "../src/main.rs"]
mod app;
// The app's code says `crate::views` and so on, and here the crate is this test.
use app::*;

use coil::{App, Method, Request, Response};

/// A visitor with the cookie and token of a page they opened.
struct Visitor {
    cookie: String,
    token: String,
}

fn body(reply: &Response) -> String {
    String::from_utf8(reply.body.clone()).unwrap()
}

fn get(path: &str) -> Response {
    App::new(routes()).handle(Request::new(Method::Get, path))
}

impl Visitor {
    fn new() -> Visitor {
        let reply = get("/");
        assert_eq!(reply.status, 200);
        let cookie = reply.header("set-cookie").unwrap().split(';').next().unwrap().to_string();
        let page = body(&reply);
        let token = page.split("name=\"_token\" value=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
        Visitor { cookie, token }
    }

    fn post(&self, path: &str, fields: &[(&str, &str)]) -> Response {
        let mut all = vec![("_token", self.token.as_str())];
        all.extend_from_slice(fields);
        let request = Request::new(Method::Post, path).with_header("cookie", &self.cookie).with_form(&all);
        App::new(routes()).handle(request)
    }

    /// Adds a chore, and returns its id.
    fn add(&self, title: &str, who: &str) -> i64 {
        goes_home(&self.post("/chores", &[("title", title), ("who", who)]));
        let json = body(&get("/api/chores"));
        let before = json.split(&format!(", \"title\": {}", coil::json_string(title))).next().unwrap();
        assert!(before.len() < json.len(), "no {title} in {json}");
        before.rsplit("\"id\": ").next().unwrap().parse().unwrap()
    }

    fn toggle(&self, id: i64) {
        goes_home(&self.post(&format!("/chores/{id}/toggle"), &[]));
    }

    fn delete(&self, id: i64) {
        goes_home(&self.post(&format!("/chores/{id}/delete"), &[]));
    }
}

fn goes_home(reply: &Response) {
    assert!(reply.status == 302 || reply.status == 303, "{}: {}", reply.status, body(reply));
    assert_eq!(reply.header("location"), Some("/"));
}

#[test]
fn adds_toggles_and_deletes() {
    let visitor = Visitor::new();
    let id = visitor.add("Crud <b>\"dishes\"</b>", " Sam ");
    let title = coil::json_string("Crud <b>\"dishes\"</b>");
    let json = |done| format!("{{\"id\": {id}, \"title\": {title}, \"who\": \"Sam\", \"done\": {done}}}");
    let page = body(&get("/"));
    assert!(page.contains("Crud &lt;b&gt;") && !page.contains("Crud <b>") && page.contains("For Sam"), "{page}");
    assert!(body(&get("/api/chores")).contains(&json(false)), "{}", body(&get("/api/chores")));
    visitor.toggle(id);
    assert!(body(&get("/api/chores")).contains(&json(true)));
    visitor.toggle(id);
    assert!(body(&get("/api/chores")).contains(&json(false)));
    visitor.delete(id);
    assert!(!body(&get("/api/chores")).contains(&format!("\"id\": {id},")));
    for action in ["toggle", "delete"] {
        assert_eq!(visitor.post(&format!("/chores/{id}/{action}"), &[]).status, 404);
    }
}

#[test]
fn lists_those_not_done_first_then_the_newest() {
    let visitor = Visitor::new();
    let ids: Vec<i64> = (1..=4).map(|n| visitor.add(&format!("Order {n}"), "")).collect();
    visitor.toggle(ids[3]);
    visitor.toggle(ids[1]);
    for text in [body(&get("/")), body(&get("/api/chores"))] {
        let at: Vec<usize> = [3, 1, 4, 2].iter().map(|n| text.find(&format!("Order {n}")).unwrap()).collect();
        assert!(at.is_sorted(), "{text}");
    }
    ids.iter().for_each(|id| visitor.delete(*id));
}

#[test]
fn gives_null_for_nobody() {
    let visitor = Visitor::new();
    let id = visitor.add("Nobody in particular", "  ");
    let reply = get("/api/chores");
    assert!(reply.header("content-type").unwrap().starts_with("application/json"));
    assert!(body(&reply).contains("\"title\": \"Nobody in particular\", \"who\": null, \"done\": false}"));
    visitor.delete(id);
}

#[test]
fn shows_the_form_again_with_what_was_typed() {
    let visitor = Visitor::new();
    let reply = visitor.post("/chores", &[("title", " "), ("who", "Alex & Kim")]);
    let page = body(&reply);
    assert_eq!(reply.status, 422);
    assert!(page.contains("value=\"Alex &amp; Kim\"") && page.matches("class=\"wrong\"").count() == 1, "{page}");

    let (title, who) = ("é".repeat(81), "w".repeat(41));
    let reply = visitor.post("/chores", &[("title", &title), ("who", &who)]);
    let page = body(&reply);
    assert_eq!(reply.status, 422);
    assert!(page.contains(&title) && page.contains(&who) && page.matches("class=\"wrong\"").count() == 2, "{page}");
    assert!(!body(&get("/api/chores")).contains(&title));
    assert_eq!(visitor.post("/chores", &[]).status, 422);
}

#[test]
fn allows_the_longest_values() {
    let visitor = Visitor::new();
    let id = visitor.add(&"é".repeat(80), &"w".repeat(40));
    visitor.delete(id);
}

#[test]
fn refuses_a_character_that_postgres_cannot_store() {
    let visitor = Visitor::new();
    let reply = visitor.post("/chores", &[("title", "Nul \0 here"), ("who", "")]);
    assert_eq!(reply.status, 422);
}

#[test]
fn does_not_find_a_chore_that_is_not_there() {
    let visitor = Visitor::new();
    for id in ["0", "-1", "one", "9223372036854775807", "9223372036854775808"] {
        for action in ["toggle", "delete"] {
            assert_eq!(visitor.post(&format!("/chores/{id}/{action}"), &[]).status, 404, "{id} {action}");
        }
    }
}

#[test]
fn refuses_a_form_without_a_token() {
    for path in ["/chores", "/chores/1/toggle", "/chores/1/delete"] {
        let reply = App::new(routes()).handle(Request::new(Method::Post, path).with_form(&[("title", "No token")]));
        assert!((400..500).contains(&reply.status), "{}", reply.status);
    }
}
