//! An app, and how it answers one request.

use crate::ctx::State;
use crate::pages::{error_page, secure, with_default};
use crate::route::{Found, find};
use crate::{Ctx, Error, Guard, Reply, Route, files};
use coil_http::{Method, Request, Response};
use coil_pg::Pool;
use coil_session::{LIFETIME, MIN_SECRET, Session};
use std::env;
use std::io::{self, Write};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// The session's cookie.
pub const COOKIE: &str = "coil_session";

/// The flash message that a visitor sees after `Guard::Auth` sent them to `/login`.
pub const NOTICE: &str = "notice";

/// Runs before a route's handler. It can answer in its place.
pub type Before = fn(&mut Ctx) -> Result<Option<Response>, Error>;
/// Can change a response.
pub type After = fn(&Ctx, Response) -> Response;
/// Writes the page for an error's status.
pub type OnError = fn(&Ctx, u16) -> Response;

/// Where the app's secret came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Secret {
    Given,
    Random,
    /// Why `COIL_SECRET` can't be used. The server doesn't start.
    Bad(&'static str),
}

pub struct App {
    pub(crate) routes: Vec<Route>,
    before: Vec<Before>,
    after: Vec<After>,
    on_error: Option<OnError>,
    public: String,
    pub(crate) database_url: Option<String>,
    pub(crate) secret_is: Secret,
    state: Arc<State>,
}

impl App {
    /// An app with these routes. It reads `COIL_SECRET` and `COIL_DATABASE_URL`, and connects only when a handler asks.
    pub fn new(routes: Vec<Route>) -> App {
        let (secret, secret_is) = read_secret(env::var("COIL_SECRET").ok());
        let database_url = env::var("COIL_DATABASE_URL").ok();
        // Fewer than threads, since Postgres lets in 100 clients by default, and most threads wait for a visitor.
        let size = setting("COIL_DATABASE_CONNECTIONS", 16).unwrap_or(16);
        let pool = database_url.as_ref().map(|url| Pool::new(url, size));
        App {
            routes,
            before: Vec::new(),
            after: Vec::new(),
            on_error: None,
            public: "public".to_string(),
            database_url,
            secret_is,
            state: Arc::new(State { secret, pool }),
        }
    }

    /// Runs `f` before the handler of each route, once the route's guards have let the request in. They run in the
    /// order that they were added, until one answers.
    pub fn before(mut self, f: Before) -> App {
        self.before.push(f);
        self
    }

    /// Runs `f` on each response but a static file's, and so on error pages too.
    pub fn after(mut self, f: After) -> App {
        self.after.push(f);
        self
    }

    /// Writes the error pages. `f` gets the status, and the response keeps it.
    pub fn on_error(mut self, f: OnError) -> App {
        self.on_error = Some(f);
        self
    }

    /// Serves static files from this folder in place of `public`.
    pub fn with_public(mut self, folder: &str) -> App {
        self.public = folder.to_string();
        self
    }

    /// Signs sessions with this, and not `COIL_SECRET`. It needs at least 32 bytes.
    pub fn with_secret(mut self, secret: &[u8]) -> App {
        self.secret_is = if secret.len() < MIN_SECRET { Secret::Bad(TOO_SHORT) } else { Secret::Given };
        self.state = Arc::new(State { secret: secret.to_vec(), pool: self.state.pool.clone() });
        self
    }

    #[cfg(not(feature = "rattle"))]
    pub(crate) fn secret(&self) -> &[u8] {
        &self.state.secret
    }

    /// Answers one request, with no socket. Its response to `HEAD` still has the body.
    pub fn handle(&self, request: Request) -> Response {
        if let Some(file) = files::find(&self.public, &request) {
            return secure(file);
        }
        let now = unix_time();
        let cookie = request.cookie(COOKIE);
        let session = match Session::start(cookie.as_deref(), &self.state.secret, now) {
            Ok(session) => session,
            Err(error) => {
                report(&format!("can't start a session: {error}"));
                return secure(error_page(500, ""));
            }
        };

        let mut ctx = Ctx { request, session, app: self.state.clone() };
        let (mut response, ran) = self.answer(&mut ctx);
        for after in &self.after {
            response = after(&ctx, response);
        }
        if !response.is_sendable() {
            report("a response has a bad status, or a control character in a header");
            response = error_page(500, "");
        }
        // With no route, nothing changed, and what was flashed is still for the page that the visitor goes to.
        if ran || cookie.is_none() {
            if !ctx.session.fits() {
                report("a session is too large for its cookie, so some of it is lost");
            }
            response = response.set_cookie(COOKIE, &ctx.session.to_cookie(&self.state.secret, now), LIFETIME);
        }
        secure(with_default(response, "cache-control", "no-cache, private"))
    }

    /// The response, and whether there was a route to run.
    fn answer(&self, ctx: &mut Ctx) -> (Response, bool) {
        match find(&self.routes, ctx.request.method, &ctx.request.path) {
            Found::Route(route, params) => {
                ctx.request.params = params;
                let response = match self.run_route(ctx, route) {
                    Ok(response) => response,
                    Err(error) => {
                        if error.status() == 500 {
                            report(&format!("{}: {error}", route.name));
                        }
                        self.error(ctx, error.status(), error.message())
                    }
                };
                (response, true)
            }
            Found::OtherMethods(allow) => {
                let response = match ctx.request.method {
                    Method::Options => Response::status(204),
                    _ => self.error(ctx, 405, ""),
                };
                (response.with_header("allow", &allow), false)
            }
            Found::Nothing => (self.error(ctx, 404, ""), false),
        }
    }

    fn run_route(&self, ctx: &mut Ctx, route: &Route) -> Reply {
        let is_exempt = route.guards.contains(&Guard::NoCsrf);
        if !coil_kernel::may_proceed(ctx.request.method.is_safe(), has_token(ctx), is_exempt) {
            return Ok(self.error(ctx, 419, ""));
        }
        for guard in route.guards {
            if let Some(response) = check_guard(*guard, ctx) {
                return Ok(response);
            }
        }
        for before in &self.before {
            if let Some(response) = before(ctx)? {
                return Ok(response);
            }
        }
        (route.handler)(ctx)
    }

    fn error(&self, ctx: &Ctx, code: u16, message: &str) -> Response {
        match self.on_error {
            Some(page) => page(ctx, code).with_status(code),
            None => error_page(code, message),
        }
    }
}

/// Whether the request has the session's CSRF token, in a header or in a form's field. One in the query doesn't count,
/// since addresses end up in logs.
fn has_token(ctx: &Ctx) -> bool {
    if let Some(token) = ctx.request.header("x-csrf-token") {
        return ctx.session.csrf_matches(token);
    }
    for (name, value) in ctx.request.form() {
        if name == "_token" {
            return ctx.session.csrf_matches(&value);
        }
    }
    false
}

/// The answer to a visitor that the guard doesn't let in.
fn check_guard(guard: Guard, ctx: &mut Ctx) -> Option<Response> {
    let is_known = ctx.session.user_id().is_some();
    match guard {
        Guard::Auth if !is_known => {
            ctx.remember_page();
            ctx.session.flash(NOTICE, "Please log in first.");
            Some(Response::redirect("/login"))
        }
        Guard::Guest if is_known => Some(Response::redirect("/")),
        _ => None,
    }
}

const TOO_SHORT: &str = "COIL_SECRET needs at least 32 bytes, which is 64 digits";

/// The secret to use, and where it came from. A bad setting gets a random one, so that `handle` still works.
fn read_secret(setting: Option<String>) -> (Vec<u8>, Secret) {
    let problem = match setting {
        None => Secret::Random,
        Some(text) => match coil_crypto::unhex(text.trim()) {
            Some(secret) if secret.len() >= MIN_SECRET => return (secret, Secret::Given),
            Some(_) => Secret::Bad(TOO_SHORT),
            None => Secret::Bad("COIL_SECRET isn't in hex"),
        },
    };
    match coil_crypto::random_bytes(MIN_SECRET) {
        Ok(secret) => (secret, problem),
        // A session refuses to start with an empty secret.
        Err(_) => (Vec::new(), Secret::Bad("the system gave no random bytes")),
    }
}

/// A positive number from the environment. It gives the reason if what is there isn't one.
pub(crate) fn setting(name: &str, default: usize) -> Result<usize, String> {
    let Ok(text) = env::var(name) else {
        return Ok(default);
    };
    match text.trim().parse::<usize>() {
        Ok(value) if value > 0 => Ok(value),
        _ => Err(format!("{name} isn't a positive number")),
    }
}

fn unix_time() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |passed| passed.as_secs())
}

/// Writes a line to standard error. `eprintln` would panic if that is closed.
pub(crate) fn report(message: &str) {
    let _ = writeln!(io::stderr(), "coil: {}", one_line(message));
}

/// Keeps a message from a database or a visitor from faking another line of the log.
pub(crate) fn one_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        out.push(if c.is_control() { ' ' } else { c });
    }
    out
}

#[cfg(all(test, not(feature = "rattle")))]
mod tests {
    use super::*;

    #[test]
    fn checks_the_secret() {
        let good = "ab".repeat(32);
        assert_eq!(read_secret(Some(format!("{good}\n"))), (vec![0xab; 32], Secret::Given));
        for bad in [String::new(), "ab".repeat(31), "xy".repeat(32), "a".repeat(65)] {
            let (secret, is) = read_secret(Some(bad));
            assert!(matches!(is, Secret::Bad(_)));
            assert_eq!(secret.len(), 32);
        }
        let (one, is) = read_secret(None);
        assert_eq!(is, Secret::Random);
        assert_ne!(one, read_secret(None).0);
    }

    #[test]
    fn keeps_a_message_on_one_line() {
        assert_eq!(one_line("a\r\nb\u{1b}[c\u{85}d"), "a  b [c d");
    }
}
