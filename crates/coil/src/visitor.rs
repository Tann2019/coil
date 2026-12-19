//! A visitor for an app's tests.

use crate::app::COOKIE;
use crate::{App, Method, Request, Response, Session};
use std::time::{SystemTime, UNIX_EPOCH};

/// Sends requests to an app with no server, and keeps its cookies between them as a browser would.
///
/// It doesn't follow redirects. Each visitor has a session of its own.
pub struct Visitor {
    app: App,
    cookies: Vec<(String, String)>,
}

impl Visitor {
    pub fn new(app: App) -> Visitor {
        Visitor { app, cookies: Vec::new() }
    }

    pub fn get(&mut self, path: &str) -> Response {
        self.send(Request::new(Method::Get, path))
    }

    /// Posts a form, with the session's CSRF token added.
    pub fn post(&mut self, path: &str, fields: &[(&str, &str)]) -> Response {
        let token = self.token();
        let mut fields = fields.to_vec();
        fields.push(("_token", &token));
        self.send(Request::new(Method::Post, path).with_form(&fields))
    }

    /// Sends a request with nothing added but the cookies, such as one that should be refused for its missing token.
    pub fn send(&mut self, request: Request) -> Response {
        let pairs: Vec<String> = self.cookies.iter().map(|(name, value)| format!("{name}={value}")).collect();
        let request = if pairs.is_empty() { request } else { request.with_header("cookie", &pairs.join("; ")) };
        let response = self.app.handle(request);
        for (name, value) in &response.headers {
            if name != "set-cookie" {
                continue;
            }
            let pair = value.split(';').next().unwrap_or("");
            if let Some((name, value)) = pair.split_once('=') {
                self.cookies.retain(|it| it.0 != name);
                self.cookies.push((String::from(name), String::from(value)));
            }
        }
        response
    }

    /// The token of the session, which starts now if there is none.
    fn token(&mut self) -> String {
        if !self.cookies.iter().any(|it| it.0 == COOKIE) {
            self.get("/");
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |passed| passed.as_secs());
        let cookie = self.cookies.iter().find(|it| it.0 == COOKIE).map(|it| it.1.as_str());
        match Session::start(cookie, self.app.secret(), now) {
            Ok(session) => String::from(session.csrf_token()),
            Err(_) => String::new(),
        }
    }
}
