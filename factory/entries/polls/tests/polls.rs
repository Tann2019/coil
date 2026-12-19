#[allow(dead_code)]
#[path = "../src/main.rs"]
mod app;
// The app's code says `crate::views` and so on, and here the crate is this test.
use app::*;

use app::controllers::polls::{option_labels, options_problem};
use app::models::poll::percent;
use coil::{App, Method, Request, Response};

/// A browser: it keeps the session's cookie, and sends the token of the last page that had one.
struct Visitor {
    cookie: String,
    token: String,
}

impl Visitor {
    fn new() -> Visitor {
        let mut visitor = Visitor { cookie: String::new(), token: String::new() };
        visitor.get("/polls/create");
        assert!(!visitor.token.is_empty());
        visitor
    }

    fn get(&mut self, path: &str) -> (u16, String) {
        let reply = self.send(Request::new(Method::Get, path));
        let body = body(&reply);
        if let Some((_, rest)) = body.split_once("name=\"_token\" value=\"") {
            self.token = String::from(rest.split('"').next().unwrap());
        }
        (reply.status, body)
    }

    fn post(&mut self, path: &str, fields: &[(&str, &str)]) -> Response {
        let token = self.token.clone();
        let mut form = vec![("_token", token.as_str())];
        form.extend_from_slice(fields);
        self.send(Request::new(Method::Post, path).with_form(&form))
    }

    fn send(&mut self, request: Request) -> Response {
        let reply = App::new(routes()).handle(request.with_header("cookie", &self.cookie));
        if let Some(cookie) = header(&reply, "set-cookie") {
            self.cookie = String::from(cookie.split(';').next().unwrap());
        }
        reply
    }

    /// Makes a poll, and gives its path.
    fn make(&mut self, question: &str, options: &str) -> String {
        let reply = self.post("/polls", &[("question", question), ("options", options)]);
        assert!((300..400).contains(&reply.status), "{}", body(&reply));
        header(&reply, "location").unwrap()
    }

    fn vote(&mut self, poll: &str, option: &str) -> Response {
        self.post(&format!("{poll}/vote"), &[("option", option)])
    }
}

fn header(reply: &Response, name: &str) -> Option<String> {
    reply.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.to_string())
}

fn body(reply: &Response) -> String {
    String::from_utf8_lossy(&reply.body).into_owned()
}

/// The values of the radio buttons.
fn option_ids(page: &str) -> Vec<String> {
    page.split("type=\"radio\" name=\"option\" value=\"").skip(1).map(|rest| String::from(rest.split('"').next().unwrap())).collect()
}

/// Each option with its votes, as "Red 1 vote, 100%".
fn shares(page: &str) -> Vec<String> {
    page.split("<li class=\"share\">")
        .skip(1)
        .map(|rest| rest.split("</li>").next().unwrap().replace("<span>", "").replace("</span>", ""))
        .collect()
}

#[test]
fn makes_a_poll_and_lists_the_newest_20() {
    let mut visitor = Visitor::new();
    let first = visitor.make("The first", "a\nb");
    let path = visitor.make("  Which <b>colour</b>?  ", "  Red \r\n\r\n   \r\n<i>Blue</i>\r\n");
    let (status, page) = visitor.get(&path);
    assert_eq!(status, 200);
    assert!(page.contains("<h1 class=\"text\">Which &lt;b&gt;colour&lt;/b&gt;?</h1>"));
    assert!(page.contains("<span>Red</span>") && page.contains("<span>&lt;i&gt;Blue&lt;/i&gt;</span>"));
    assert_eq!(option_ids(&page).len(), 2);

    for _ in 0..19 {
        visitor.make("Another", "a\nb");
    }
    // Other tests may add polls at the same time, so this only checks what they can't change.
    let (status, list) = visitor.get("/");
    assert_eq!(status, 200);
    assert_eq!(list.matches("<li><a href=\"/polls/").count(), 20);
    assert!(!list.contains(&format!("\"{first}\"")));
}

#[test]
fn refuses_bad_polls() {
    let mut visitor = Visitor::new();
    let many = "1\n2\n3\n4\n5\n6\n7\n8\n9";
    let long_question = "é".repeat(201);
    let long_option = format!("a\n{}", "é".repeat(101));
    for (question, options) in [
        ("", "a\nb"),
        ("   ", "a\nb"),
        (long_question.as_str(), "a\nb"),
        ("Q\0", "a\nb"),
        ("Unstored?", ""),
        ("Unstored?", "a"),
        ("Unstored?", "a\n\n  \n"),
        ("Unstored?", "a\n a "),
        ("Unstored?", "a\nb\0"),
        ("Unstored?", many),
        ("Unstored?", long_option.as_str()),
    ] {
        let reply = visitor.post("/polls", &[("question", question), ("options", options)]);
        assert_eq!(reply.status, 422, "{question:?} {options:?}");
        assert_eq!(body(&reply).matches("class=\"wrong\"").count(), 1, "{question:?} {options:?}");
    }
    assert_eq!(visitor.post("/polls", &[]).status, 422);
    let reply = visitor.post("/polls", &[("question", "Keep \"me\""), ("options", "</textarea>")]);
    assert!(body(&reply).contains("value=\"Keep &#34;me&#34;\""));
    assert!(body(&reply).contains("&lt;/textarea&gt;"));
    assert!(!visitor.get("/").1.contains("Unstored?"));
    // The limits themselves are fine.
    visitor.make(&"é".repeat(200), &format!("1\n2\n3\n4\n5\n6\n7\n{}", "é".repeat(100)));
}

#[test]
fn counts_one_vote_for_each_visitor() {
    let mut first = Visitor::new();
    let poll = first.make("Colour?", "Red\nBlue\nGreen");
    let results = format!("{poll}/results");
    assert_eq!(shares(&first.get(&results).1), ["Red 0 votes, 0%", "Blue 0 votes, 0%", "Green 0 votes, 0%"]);

    let (_, page) = first.get(&poll);
    assert!(shares(&page).is_empty());
    let ids = option_ids(&page);
    let before = first.cookie.clone();
    let reply = first.vote(&poll, &ids[0]);
    assert_eq!(header(&reply, "location").as_deref(), Some(poll.as_str()));
    let after_one = ["Red 1 vote, 100%", "Blue 0 votes, 0%", "Green 0 votes, 0%"];
    let (_, page) = first.get(&poll);
    assert_eq!(shares(&page), after_one);
    assert!(option_ids(&page).is_empty());

    assert_eq!(header(&first.vote(&poll, &ids[1]), "location").as_deref(), Some(poll.as_str()));
    // Nor does it help to send the cookie from before the vote.
    first.cookie = before;
    first.vote(&poll, &ids[1]);
    assert_eq!(shares(&first.get(&results).1), after_one);

    let mut second = Visitor::new();
    assert_eq!(option_ids(&second.get(&poll).1), ids);
    second.vote(&poll, &ids[1]);
    let mut third = Visitor::new();
    third.vote(&poll, &ids[1]);
    let expected = ["Red 1 vote, 33%", "Blue 2 votes, 67%", "Green 0 votes, 0%"];
    assert_eq!(shares(&second.get(&poll).1), expected);
    assert_eq!(shares(&Visitor::new().get(&results).1), expected);
}

#[test]
fn refuses_bad_votes() {
    let mut visitor = Visitor::new();
    let other = visitor.make("Other?", "x\ny");
    let foreign = option_ids(&visitor.get(&other).1);
    let poll = visitor.make("This?", "a\nb");
    assert_eq!(visitor.post(&format!("{poll}/vote"), &[]).status, 422);
    for option in ["", "a", "-1", "0", "99999999999999999999", foreign[0].as_str()] {
        let reply = visitor.vote(&poll, option);
        assert_eq!(reply.status, 422, "{option:?}");
        assert!(body(&reply).contains("class=\"wrong\""));
    }
    assert_eq!(shares(&visitor.get(&format!("{poll}/results")).1), ["a 0 votes, 0%", "b 0 votes, 0%"]);
    assert_eq!(shares(&visitor.get(&format!("{other}/results")).1), ["x 0 votes, 0%", "y 0 votes, 0%"]);
    // A vote in one poll doesn't use up the vote in another.
    visitor.vote(&other, &foreign[0]);
    assert_eq!(option_ids(&visitor.get(&poll).1).len(), 2);
}

#[test]
fn a_missing_poll_gives_404() {
    let mut visitor = Visitor::new();
    for path in ["/polls/999999999", "/polls/999999999/results", "/polls/abc", "/polls/99999999999999999999", "/missing"] {
        assert_eq!(visitor.get(path).0, 404, "{path}");
    }
    assert_eq!(visitor.vote("/polls/999999999", "1").status, 404);
}

#[test]
fn reads_options_and_rounds_shares() {
    assert_eq!(option_labels(" a \r\n\r\n\t\nb c\n"), ["a", "b c"]);
    assert!(options_problem(&option_labels("a\nA")).is_none());
    assert!(options_problem(&option_labels("a\nb\na")).is_some());
    assert_eq!([percent(0, 0), percent(1, 3), percent(2, 3), percent(1, 8), percent(5, 5)], [0, 33, 67, 13, 100]);
}
