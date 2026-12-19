# Coil architecture

Coil is a Laravel-style web framework for Rattle. This file fixes the names and signatures that the parts share.
Change a signature here first, then in the code.

## Two compilers, one source

Every crate under `crates/` is written as `.rs` files in Rattle's Rust dialect. So the same source builds with:

- **rustc**, for fast tests and as an independent check of behavior;
- **rattle**, which is the real target, and the only one that gives proofs.

A few small modules are plain Rattle (`.rt`) with contracts. Those also have a Rust twin under `reference/`, which rustc
builds in their place. `factory/compare_twin.py` checks that the two agree.

### Rules for dialect code

- `std` only, and no external crates. No `dyn` where an enum, a generic or a plain `fn` pointer will do.
- A panic kills the whole server. Never use `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!`, `a[i]`, `&s[i..j]`,
  or unchecked `+ - *` on numbers that come from a request. Use `get`, `?`, `checked_*`, `saturating_*`, `split_once`.
  Tests may use them.
- No procedural macros, `include_bytes!`, build scripts, `static mut`, `union`, `asm!` or `async`.
- `macro_rules!` only. `#[derive(Clone, Debug, PartialEq, Eq, Default)]` is fine.
- No `HashMap` keyed by request data, whose seed is fixed in Rattle. Use `Vec<(String, String)>`, with a limit on its length.
- Prefer simple loops and named functions to long iterator chains. Keep functions short, crates under about 1,000 lines,
  and avoid clever lifetimes: take `&str`, return `String`.
- Contracts can't prove constant time, so don't claim it.
- Anything only Rattle has goes behind `#[cfg(feature = "rattle")]`, which the Bazel rule sets.

## Crates, lowest first

| Crate | Job | Uses |
|---|---|---|
| `coil_kernel` | The four decisions that have contracts: escaping, header values, paths, and who may change data | |
| `coil_html` | `Html` and escaping | `coil_kernel` |
| `coil_crypto` | SHA-256, HMAC, PBKDF2, base64, hex, random bytes | |
| `coil_http` | Requests, responses, parsing, cookies, forms | `coil_html`, `coil_kernel` |
| `coil_pg` | Postgres wire protocol, `Sql`, pool | `coil_crypto` |
| `coil_model` | `model!`, query builder, migrations | `coil_pg`, `coil_crypto` |
| `coil_session` | Signed cookie sessions, flash, CSRF, passwords | `coil_crypto` |
| `coil_validate` | Form validation | `coil_http` |
| `coil` | App, routes, middleware, server, command line of an app; re-exports the rest | all |

`cli/` is the `coil` command. It is ordinary Rust (rustc only), with no dependencies, since a Rattle program can't start a process.

## Shared types

```rust
// coil_html
pub struct Html(/* private String */);
impl Html { pub fn new() -> Html; pub fn raw(trusted: String) -> Html; pub fn text(text: &str) -> Html;
            pub fn push_raw(&mut self, trusted: &str); pub fn push_text(&mut self, text: &str);
            pub fn push_html(&mut self, html: &Html); pub fn as_str(&self) -> &str; pub fn into_string(self) -> String; }
pub fn escape(text: &str) -> String;          // & < > " '

// coil_http
pub enum Method { Get, Head, Post, Put, Patch, Delete, Options }     // Copy
impl Method { pub fn parse(text: &str) -> Option<Method>; pub fn as_str(self) -> &'static str; pub fn is_safe(self) -> bool; }
pub type Pairs = Vec<(String, String)>;
pub struct Request { pub method: Method, pub path: String, pub query: Pairs, pub headers: Pairs /* lowercase names */,
                     pub params: Pairs /* route parameters */, pub body: Vec<u8>, pub peer: String }
impl Request { pub fn new(method: Method, path: &str) -> Request;      // for tests
               pub fn header(&self, name: &str) -> Option<&str>; pub fn cookie(&self, name: &str) -> Option<String>;
               pub fn param(&self, name: &str) -> Option<&str>; pub fn query(&self, name: &str) -> Option<&str>;
               pub fn form(&self) -> Pairs; pub fn input(&self, name: &str) -> Option<String>; }  // the form, then the query
pub struct Response { pub status: u16, pub headers: Pairs, pub body: Vec<u8> }
impl Response { pub fn html(page: Html) -> Response; pub fn text(text: &str) -> Response; pub fn json(json: String) -> Response;
                pub fn redirect(to: &str) -> Response /* 303 */; pub fn status(code: u16) -> Response;
                pub fn with_status(self, code: u16) -> Response; pub fn with_header(self, name: &str, value: &str) -> Response; }
pub enum Head { Partial, Done { request: Request, head_len: usize, body_len: usize }, Bad(u16) }
pub fn parse_head(bytes: &[u8]) -> Head;      // never panics; limits: 16 KiB head, 100 headers, 1 MiB body
pub fn write_response(response: &Response, head_only: bool, keep_alive: bool) -> Vec<u8>;   // refuses CR and LF in headers

// coil_crypto
pub fn sha256(data: &[u8]) -> [u8; 32];  pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32];
pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], rounds: u32) -> [u8; 32];
pub fn hex(bytes: &[u8]) -> String;  pub fn unhex(text: &str) -> Option<Vec<u8>>;
pub fn base64(bytes: &[u8]) -> String;  pub fn unbase64(text: &str) -> Option<Vec<u8>>;      // standard, padded
pub fn same_bytes(a: &[u8], b: &[u8]) -> bool;  pub fn random_bytes(count: usize) -> std::io::Result<Vec<u8>>;

// coil_pg
pub enum Value { Null, Bool(bool), Int(i64), Text(String) }            // From<&str>, String, i64, i32, bool, Option<T>
pub struct Sql;                                                        // text built only from &'static str pieces
impl Sql { pub fn new(text: &'static str) -> Sql; pub fn push(&mut self, text: &'static str); pub fn bind(&mut self, value: Value); }
pub struct Row;  impl Row { pub fn value(&self, column: &str) -> Option<&Value>; pub fn text(&self, column: &str) -> Result<String, DbError>;
                            pub fn int(&self, column: &str) -> Result<i64, DbError>; pub fn bool(&self, column: &str) -> Result<bool, DbError>; }
pub struct DbError { pub code: String, pub message: String }
pub struct Db;                                                         // one connection
impl Db { pub fn connect(url: &str) -> Result<Db, DbError>; pub fn query(&mut self, sql: &Sql) -> Result<Vec<Row>, DbError>;
          pub fn execute(&mut self, sql: &Sql) -> Result<u64, DbError>; pub fn run_script(&mut self, script: &str) -> Result<(), DbError>; }
pub struct Pool;  impl Pool { pub fn new(url: &str, size: usize) -> Pool; pub fn get(&self) -> Result<PoolGuard, DbError>; }  // guard derefs to Db

// coil_model: model! { #[table = "posts"] pub struct Post { pub id: i64, pub title: String, .. } }
pub trait Model { const TABLE; fn columns() -> &'static [&'static str]; fn from_row(row: &Row) -> Result<Self, DbError>; }
Post::find(db, id) -> Result<Option<Post>, DbError>;  Post::all(db) -> Result<Vec<Post>, DbError>;  Post::delete(db, id) -> Result<bool, DbError>;
Post::create(db, &[("title", title.into())]) -> Result<Post, DbError>;  Post::update(db, id, &[..]) -> Result<bool, DbError>;
Post::query().filter("user_id", "=", 3.into()).order_by_desc("id").limit(20).get(db) / .first(db) / .count(db)
pub fn migrate(db: &mut Db, folder: &str) -> Result<Vec<String>, DbError>;        // NNNN_name.sql, in order, each in a transaction

// coil_session
pub struct Session;  impl Session { pub fn get(&self, key: &str) -> Option<&str>; pub fn put(&mut self, key: &str, value: &str);
    pub fn forget(&mut self, key: &str); pub fn clear(&mut self); pub fn flash(&mut self, key: &str, value: &str);
    pub fn csrf_token(&self) -> &str; pub fn regenerate(&mut self) -> std::io::Result<()>; pub fn user_id(&self) -> Option<i64>;
    pub fn log_in(&mut self, user_id: i64) -> std::io::Result<()>; pub fn log_out(&mut self) -> std::io::Result<()>;
    pub fn start(cookie: Option<&str>, secret: &[u8], now: u64) -> std::io::Result<Session>; pub fn to_cookie(&self, secret: &[u8], now: u64) -> String; }
pub fn hash_password(password: &str) -> std::io::Result<String>;  pub fn check_password(password: &str, hash: &str) -> bool;

// coil_validate
pub struct Form;  impl Form { pub fn new(request: &Request) -> Form; pub fn required(self, field: &'static str) -> Form; /* max, min, email, same.. */
    pub fn get(&self, field: &str) -> &str /* trimmed, "" if absent */; pub fn fails(&self) -> bool; pub fn errors(&self) -> &Errors; pub fn fail(&mut self, field: &'static str, message: &str); }
pub struct Errors;  impl Errors { pub fn first(&self, field: &str) -> Option<&str>; pub fn is_empty(&self) -> bool; }     // Clone, Default

// coil
pub struct Ctx { pub request: Request, pub session: Session, pub app: Arc<State> }
impl Ctx { pub fn db(&self) -> Result<PoolGuard, Error>; pub fn param_id(&self, name: &str) -> Result<i64, Error> /* 404 if bad */; pub fn user_id(&self) -> Option<i64>; }
pub enum Error { NotFound, Forbidden, BadRequest(String), Db(DbError), Internal(String) }     // From<DbError>, From<io::Error>
pub type Reply = Result<Response, Error>;   pub type Handler = fn(&mut Ctx) -> Reply;
pub enum Guard { Auth, Guest, NoCsrf }
pub struct Route { pub method: Method, pub pattern: &'static str, pub name: &'static str /* "posts::show" */, pub handler: Handler, pub guards: &'static [Guard] }
pub struct App;  impl App { pub fn new(routes: Vec<Route>) -> App; pub fn before(self, f: fn(&mut Ctx) -> Result<Option<Response>, Error>) -> App;
    pub fn after(self, f: fn(&Ctx, Response) -> Response) -> App; pub fn on_error(self, f: fn(&Ctx, u16) -> Response) -> App;
    pub fn handle(&self, request: Request) -> Response /* no socket; tests use this */; pub fn run(self) /* the app's command line */; }
```

`routes!` (exported by `coil`) expands to `pub fn routes() -> Vec<Route>`:

```rust
coil::routes! {
    get  "/posts"        => posts::index;
    post "/posts"        => posts::store, [Auth];
    get  "/posts/{post}" => posts::show;
}
```

A state-changing method needs a valid CSRF token (form field `_token` or header `x-csrf-token`) unless its route says `NoCsrf`.

Newer parts: `coil::Visitor` is a test client that keeps cookies, `coil::safe_url` (as `url(..)` in templates) refuses
`javascript:`, `Ctx::intended` sends a visitor back after a login, and `Response::body_text` is for tests.

## Building with Rattle

`coil build --with rattle` compiles and proves nothing. `coil build --prove` runs Bazel, which proves that the program is
memory safe and that the kernel keeps its contracts. Two things needed a word in the build: constants of type `Duration`
need `const_eval = True` in their crate's rule, and the call that reads random bytes needs the default proof rules, which
`crates/coil_crypto/proofs/Lib.antt` turns on.

## An app's command line

`APP serve [--port 8000]`, `APP routes --json`, `APP migrate`, `APP schema --json`. Settings come from the environment:
`COIL_PORT`, `COIL_DATABASE_URL` (`postgres://user:pass@host:port/name`), `COIL_SECRET` (hex, at least 32 bytes), `COIL_THREADS` (64), `COIL_PER_ADDRESS`
(half the threads: the most connections that one client keeps while all threads are taken; behind a proxy, set it to
`COIL_THREADS`), `COIL_DATABASE_CONNECTIONS` (16). Each connection has a thread, so a real site needs a proxy in front.

## An app's folders

```
app/
  src/main.rs            routes and App::new(..).run()
  src/controllers/*.rs   handlers
  src/models/*.rs        model! blocks
  src/views.rs           generated from views/ by `coil`; never edited
  views/**/*.coil.html   templates
  public/                static files, served from /
  database/migrations/   NNNN_name.sql
  tests/                 *.rs, run by rustc against App::handle
```

## Templates

`views/posts/show.coil.html` becomes `pub fn posts_show(..) -> Html` in `src/views.rs`.

```html
@args(post: &Post, page: &Page)
@layout('layouts.app', page, &post.title)      <!-- calls layouts_app(page, &post.title, slot) -->
<h1>{{ post.title }}</h1>                      <!-- always escaped -->
{!! post.body_html() !!}                       <!-- must have type Html, so it can't take a String -->
@if (post.is_draft) <em>Draft</em> @elseif (x) .. @else .. @endif
@foreach (tag in post.tags()) <li>{{ tag }}</li> @endforeach
@include('partials.nav', page)
@csrf(page.csrf)
```

A layout declares `slot: &Html` last in `@args`, and prints it with `{!! slot !!}`. Every `{{ }}` takes anything that is `Display`.
