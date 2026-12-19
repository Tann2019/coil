//! `App::handle`, end to end and with no socket.

use coil::prelude::*;
use coil::{COOKIE, is_local};
use std::fs;
use std::path::PathBuf;

mod pages {
    use coil::prelude::*;

    pub fn home(ctx: &mut Ctx) -> Reply {
        Ok(Response::text(&format!("home {:?} {:?}", ctx.user_id(), ctx.session.get("notice"))))
    }

    pub fn token(ctx: &mut Ctx) -> Reply {
        Ok(Response::text(ctx.session.csrf_token()))
    }

    pub fn login_form(ctx: &mut Ctx) -> Reply {
        Ok(Response::text(ctx.session.get("notice").unwrap_or("")))
    }

    pub fn login(ctx: &mut Ctx) -> Reply {
        ctx.session.log_in(7)?;
        Ok(ctx.intended("/home"))
    }

    pub fn logout(ctx: &mut Ctx) -> Reply {
        ctx.session.log_out()?;
        Ok(Response::redirect("/"))
    }

    pub mod admin {
        use super::*;

        pub fn secret(ctx: &mut Ctx) -> Reply {
            Ok(Response::text(&format!("secret of {:?}", ctx.user_id())))
        }
    }
}

mod posts {
    use coil::prelude::*;

    pub fn show(ctx: &mut Ctx) -> Reply {
        Ok(Response::text(&format!("post {}", ctx.param_id("post")?)))
    }

    pub fn new(_: &mut Ctx) -> Reply {
        Ok(Response::html(Html::text("new <post>")))
    }

    pub fn store(ctx: &mut Ctx) -> Reply {
        let title = ctx.request.input("title").ok_or(Error::BadRequest("no <title>".to_string()))?;
        ctx.session.flash("status", &title);
        Ok(Response::redirect("/flash"))
    }

    pub fn flash(ctx: &mut Ctx) -> Reply {
        Ok(Response::text(ctx.session.get("status").unwrap_or("nothing")))
    }
}

mod broken {
    use coil::prelude::*;

    pub fn database(ctx: &mut Ctx) -> Reply {
        ctx.db()?;
        Ok(Response::text("connected"))
    }

    pub fn error(_: &mut Ctx) -> Reply {
        Err(Error::Internal("the password is hunter2".to_string()))
    }

    pub fn forbidden(_: &mut Ctx) -> Reply {
        Err(Error::Forbidden)
    }

    pub fn header(_: &mut Ctx) -> Reply {
        Ok(Response::text("hello").with_header("x-name", "a\r\nset-cookie: evil=1"))
    }
}

coil::routes! {
    get    "/"               => pages::home;
    get    "/token"          => pages::token;
    get    "/login"          => pages::login_form, [Guest];
    post   "/login"          => pages::login, [Guest,];
    post   "/logout"         => pages::logout, [Auth];
    get    "/admin"          => pages::admin::secret, [Auth];
    get    "/posts/{post}"   => posts::show;
    get    "/posts/new"      => posts::new;
    post   "/posts"          => posts::store;
    delete "/posts/{post}"   => posts::show;
    post   "/hook"           => posts::flash, [NoCsrf];
    get    "/flash"          => posts::flash;
    get    "/broken/db"      => broken::database;
    get    "/broken/error"   => broken::error;
    get    "/broken/no"      => broken::forbidden;
    get    "/broken/header"  => broken::header;
}

const SECRET: &[u8] = b"a secret for tests, of 32 bytes or more";

fn app() -> App {
    App::new(routes()).with_secret(SECRET).with_public("does/not/exist")
}

fn text(response: &Response) -> String {
    String::from_utf8(response.body.clone()).unwrap()
}

/// A browser: it keeps the session's cookie, and knows the token of its forms.
struct Browser {
    app: App,
    cookie: Option<String>,
}

impl Browser {
    fn new(app: App) -> Browser {
        Browser { app, cookie: None }
    }

    fn send(&mut self, mut request: Request) -> Response {
        if let Some(cookie) = &self.cookie {
            request = request.with_header("cookie", cookie);
        }
        let response = self.app.handle(request);
        if let Some(set) = response.header("set-cookie") {
            let (pair, rest) = set.split_once(';').unwrap();
            assert!(pair.starts_with(&format!("{COOKIE}=")));
            assert!(rest.contains("HttpOnly") && rest.contains("SameSite=Lax") && rest.contains("Path=/"));
            self.cookie = Some(pair.to_string());
        }
        response
    }

    fn get(&mut self, path: &str) -> Response {
        self.send(Request::new(Method::Get, path))
    }

    fn post(&mut self, path: &str, fields: &[(&str, &str)]) -> Response {
        let token = text(&self.get("/token"));
        let mut fields = fields.to_vec();
        fields.push(("_token", &token));
        self.send(Request::new(Method::Post, path).with_form(&fields))
    }
}

#[test]
fn the_macro_names_handlers_by_their_paths() {
    let routes = routes();
    assert_eq!(routes.len(), 16);
    assert_eq!((routes[0].name, routes[0].pattern, routes[0].method), ("pages::home", "/", Method::Get));
    assert_eq!((routes[5].name, routes[5].guards), ("pages::admin::secret", &[Guard::Auth][..]));
    assert_eq!(routes[9].method, Method::Delete);
}

#[test]
fn finds_the_route_and_its_parameter() {
    let app = app();
    let get = |path: &str| app.handle(Request::new(Method::Get, path));
    assert_eq!(text(&get("/posts/42")), "post 42");
    assert_eq!(text(&get("/posts/new")), "new &lt;post&gt;");
    for bad in ["/posts/0", "/posts/-1", "/posts/+1", "/posts/x", "/posts/99999999999999999999", "/posts/1%202", "/nothing"] {
        assert_eq!(get(bad).status, 404, "{bad}");
    }
}

#[test]
fn answers_other_methods() {
    let app = app();
    let wrong = app.handle(Request::new(Method::Put, "/posts/1"));
    assert_eq!((wrong.status, wrong.header("allow")), (405, Some("GET, HEAD, OPTIONS, DELETE")));
    let asked = app.handle(Request::new(Method::Options, "/posts"));
    assert_eq!((asked.status, asked.header("allow")), (204, Some("POST, OPTIONS")));
    assert_eq!(app.handle(Request::new(Method::Head, "/posts/1")).status, 200);
    assert_eq!(app.handle(Request::new(Method::Head, "/posts")).status, 405);
}

#[test]
fn a_change_needs_the_sessions_token() {
    let mut browser = Browser::new(app());
    let token = text(&browser.get("/token"));
    assert!(token.len() >= 32);
    let post = || Request::new(Method::Post, "/posts");

    assert_eq!(browser.send(post().with_form(&[("title", "a")])).status, 419);
    assert_eq!(browser.send(post().with_form(&[("title", "a"), ("_token", "")])).status, 419);
    assert_eq!(browser.send(post().with_form(&[("title", "a"), ("_token", "x")])).status, 419);
    assert_eq!(browser.send(post().with_header("x-csrf-token", "x").with_form(&[("_token", &token)])).status, 419);
    let in_query = Request::new(Method::Post, &format!("/posts?_token={token}"));
    assert_eq!(browser.send(in_query).status, 419);
    assert_eq!(browser.send(post().with_form(&[("title", "a"), ("_token", &token)])).status, 303);
    assert_eq!(browser.send(post().with_header("x-csrf-token", &token).with_form(&[("title", "a")])).status, 303);
    assert_eq!(browser.send(Request::new(Method::Delete, "/posts/1")).status, 419);

    // The token of one session is no good in another, or with no session at all.
    let mut other = Browser::new(app());
    other.get("/token");
    assert_eq!(other.send(post().with_form(&[("title", "a"), ("_token", &token)])).status, 419);
    assert_eq!(app().handle(post().with_form(&[("title", "a"), ("_token", &token)])).status, 419);
    // A webhook needs none.
    assert_eq!(app().handle(Request::new(Method::Post, "/hook")).status, 200);
}

#[test]
fn flash_data_lasts_for_one_request() {
    let mut browser = Browser::new(app());
    let response = browser.post("/posts", &[("title", "saved é")]);
    assert_eq!((response.status, response.header("location")), (303, Some("/flash")));
    // A request that finds no route, such as for an icon, leaves it for the page.
    let icon = browser.get("/favicon.ico");
    assert_eq!((icon.status, icon.header("set-cookie")), (404, None));
    assert_eq!(text(&browser.get("/flash")), "saved é");
    assert_eq!(text(&browser.get("/flash")), "nothing");
}

#[test]
fn guards_send_visitors_where_they_belong() {
    let mut browser = Browser::new(app());
    let response = browser.get("/admin?tab=a%26b&q=%C3%A9");
    assert_eq!((response.status, response.header("location")), (303, Some("/login")));
    assert_eq!(text(&browser.get("/login")), "Please log in first.");

    let response = browser.post("/login", &[]);
    assert_eq!(response.header("location"), Some("/admin?tab=a%26b&q=%C3%A9"));
    assert_eq!(text(&browser.get("/admin")), "secret of Some(7)");
    assert_eq!(browser.get("/login").header("location"), Some("/"));

    browser.post("/logout", &[]);
    assert_eq!(browser.get("/admin").status, 303);
    // The last page was remembered again, and only a login forgets it.
    assert_eq!(browser.post("/login", &[]).header("location"), Some("/admin"));
    browser.post("/logout", &[]);
    assert_eq!(browser.post("/login", &[]).header("location"), Some("/home"));
}

#[test]
fn a_login_changes_the_token() {
    let mut browser = Browser::new(app());
    let before = text(&browser.get("/token"));
    browser.post("/login", &[]);
    assert_ne!(text(&browser.get("/token")), before);
}

#[test]
fn never_remembers_a_page_of_another_site() {
    fn anywhere(_: &mut Ctx) -> Reply {
        Ok(Response::status(200))
    }
    let mut routes = routes();
    routes.push(Route { method: Method::Get, pattern: "//{host}", name: "odd", handler: anywhere, guards: &[Guard::Auth] });
    let mut browser = Browser::new(App::new(routes).with_secret(SECRET));
    assert_eq!(browser.get("//evil.example").header("location"), Some("/login"));
    assert_eq!(browser.post("/login", &[]).header("location"), Some("/home"));
    assert!(is_local("/home") && !is_local("//evil.example"));
}

#[test]
fn a_cookie_from_another_secret_is_ignored() {
    let mut browser = Browser::new(app());
    browser.post("/login", &[]);
    assert_eq!(text(&browser.get("/")), "home Some(7) None");
    browser.app = App::new(routes()).with_secret(b"another secret that is also long enough");
    assert_eq!(text(&browser.get("/")), "home None None");
    browser.cookie = Some(format!("{COOKIE}=nonsense"));
    assert_eq!(text(&browser.get("/")), "home None None");
}

#[test]
fn errors_keep_their_details_from_the_visitor() {
    let app = app();
    let get = |path: &str| app.handle(Request::new(Method::Get, path));
    let error = get("/broken/error");
    assert_eq!(error.status, 500);
    assert!(!text(&error).contains("hunter2"));
    assert_eq!(get("/broken/no").status, 403);
    let split = get("/broken/header");
    assert_eq!(split.status, 500);
    assert!(split.is_sendable() && !text(&split).contains("hello"));

    let mut browser = Browser::new(app);
    let bad = browser.post("/posts", &[]);
    assert_eq!(bad.status, 400);
    assert!(text(&bad).contains("no &lt;title&gt;"));
}

#[test]
fn a_handler_without_a_database_gets_an_error() {
    if std::env::var("COIL_DATABASE_URL").is_err() {
        assert_eq!(app().handle(Request::new(Method::Get, "/broken/db")).status, 500);
    }
}

#[test]
fn every_response_has_the_security_headers() {
    let app = app();
    for path in ["/", "/nothing", "/broken/error", "/admin"] {
        let response = app.handle(Request::new(Method::Get, path));
        let policy = response.header("content-security-policy").unwrap();
        assert!(policy.contains("default-src 'self'") && policy.contains("frame-ancestors 'none'"));
        assert!(policy.contains("form-action 'self'") && !policy.contains("unsafe"));
        assert_eq!(response.header("x-content-type-options"), Some("nosniff"));
        assert!(response.header("referrer-policy").is_some());
        assert_eq!(response.header("cache-control"), Some("no-cache, private"));
    }
}

#[test]
fn hooks_run_around_handlers() {
    fn closed(ctx: &mut Ctx) -> Result<Option<Response>, Error> {
        if ctx.request.query("closed").is_some() {
            return Ok(Some(Response::text("closed")));
        }
        if ctx.request.query("fail").is_some() {
            return Err(Error::Forbidden);
        }
        ctx.session.put("seen", "yes");
        Ok(None)
    }
    fn stamp(ctx: &Ctx, response: Response) -> Response {
        response.with_header("x-seen", ctx.session.get("seen").unwrap_or("no"))
    }
    fn page(ctx: &Ctx, code: u16) -> Response {
        Response::text(&format!("{code} at {}", ctx.request.path))
    }
    let app = app().before(closed).after(stamp).on_error(page);
    let get = |path: &str| app.handle(Request::new(Method::Get, path));

    assert_eq!(get("/").header("x-seen"), Some("yes"));
    assert_eq!(text(&get("/?closed")), "closed");
    let failed = get("/?fail");
    assert_eq!((failed.status, text(&failed).as_str()), (403, "403 at /"));
    let missing = get("/no/page");
    assert_eq!((missing.status, text(&missing).as_str()), (404, "404 at /no/page"));
    assert_eq!(missing.header("x-seen"), Some("no"));
    // A guard comes before the hooks.
    assert_eq!(get("/admin?closed").status, 303);
}

#[test]
fn a_short_secret_signs_nothing() {
    let app = App::new(routes()).with_secret(b"short");
    let response = app.handle(Request::new(Method::Get, "/"));
    assert_eq!((response.status, response.header("set-cookie")), (500, None));
}

/// A folder of its own for a test, with files around and inside `public`.
fn folder(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("coil-{}-{name}", std::process::id()));
    fs::create_dir_all(root.join("public/img.d")).unwrap();
    fs::write(root.join("secret.txt"), "secret").unwrap();
    fs::write(root.join("public/app.css"), "a{}").unwrap();
    fs::write(root.join("public/.env"), "secret").unwrap();
    fs::write(root.join("public/noext"), "x").unwrap();
    fs::write(root.join("public/img.d/a b.png"), [0x89, 0, 255]).unwrap();
    root
}

#[test]
fn serves_static_files_and_nothing_else() {
    let root = folder("files");
    let app = app().with_public(root.join("public").to_str().unwrap());
    let get = |path: &str| app.handle(Request::new(Method::Get, path));

    let file = get("/app.css");
    assert_eq!((file.status, text(&file).as_str()), (200, "a{}"));
    assert_eq!(file.header("content-type"), Some("text/css; charset=utf-8"));
    assert_eq!(file.header("set-cookie"), None);
    assert_eq!(file.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(get("/img.d/a%20b.png").body, [0x89, 0, 255]);
    assert_eq!(app.handle(Request::new(Method::Head, "/app.css")).status, 200);
    assert_eq!(app.handle(Request::new(Method::Post, "/app.css")).status, 404);

    let tag = file.header("etag").unwrap();
    let again = app.handle(Request::new(Method::Get, "/app.css").with_header("if-none-match", &format!("\"x\", {tag}")));
    assert_eq!((again.status, again.body.len()), (304, 0));
    let other = app.handle(Request::new(Method::Get, "/app.css").with_header("if-none-match", "\"x\""));
    assert_eq!(other.status, 200);

    for bad in [
        "/../secret.txt", "/%2e%2e/secret.txt", "/img.d/../../secret.txt", "/..%2Fsecret.txt", "/..%5Csecret.txt", "/.env",
        "//app.css", "/img.d", "/img.d/", "/noext", "/app.css%00.png", "/./app.css", "/missing.css",
    ] {
        let response = get(bad);
        assert_eq!(response.status, 404, "{bad}");
        assert!(!text(&response).contains("secret"));
    }
    fs::remove_dir_all(root).unwrap();
}
