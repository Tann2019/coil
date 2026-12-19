# Chores

A web app made with Coil, a framework in the style of Laravel for Rattle, which is a verified language with Rust's syntax. The same source also builds with rustc.

## Commands

| Command | What it does |
|---|---|
| `coil check --json` | Checks templates and code, then compiles. Run it after every change. |
| `coil test` | Runs `tests/` |
| `coil serve` | Runs the app on http://127.0.0.1:8000, and again after each change |
| `coil make:resource Post` | Writes a model, migration, controller, views and test, and prints the routes to add |
| `coil routes --json`, `coil schema --json` | List the routes, and the database's tables |
| `coil db:start`, `coil migrate` | Start a local Postgres, and create its tables |

`coil help` lists the rest.

## Where things are

| Path | What it holds |
|---|---|
| `src/main.rs` | The routes |
| `src/controllers/` | Handlers, which take a `&mut Ctx` and return a `Reply` |
| `src/models/` | `coil::model!` blocks, one for each table |
| `src/page.rs` | What the layout needs, and helpers for templates |
| `src/views.rs` | Generated from `views/`. Never edit it. |
| `views/posts/show.coil.html` | The template of `views::posts_show(..)` |
| `database/migrations/` | `NNNN_name.sql`. Add a new one rather than edit one that has run. |
| `coil.toml` | Where Coil is, and what templates can name (`views_use`) |

## Rules

- **A panic ends the whole server.** So don't use `unwrap`, `expect`, `panic!`, `a[i]` or `&s[i..j]` outside tests, nor unchecked arithmetic on numbers from a request. Use `?`, `get`, `ok_or(Error::NotFound)?` and `checked_add`.
- **Use `std` only.** There are no other crates, procedural macros, `async` or build scripts.
- **Text from a visitor goes through `{{ }}`,** which escapes it. `{!! !!}` takes only an `Html`, and never pass a visitor's text to `Html::raw`.
- **SQL values go in as values,** with `.filter("title", "=", title.into())` or `Sql::bind`.
- **A form that posts needs `@csrf(page.csrf)`.**
- **To keep a line that `coil check` refuses,** write the reason above it: `// coil: allow(index) the array has 4 items`.

## Templates

```html
@args(page: &Page, posts: &[Post])
@layout('layouts.app', page)
@foreach (post in posts)
<a href="/posts/{{ post.id }}">{{ post.title }}</a>
@endforeach
@if (posts.is_empty()) <p>Nothing yet.</p> @else <p>{{ posts.len() }} posts</p> @endif
@include('partials.wrong', form, "title")
<a href="{{ url(page.next_link()) }}">Next</a>
```

What is in the parentheses and braces is Rust. A URL that starts with a value needs `url(..)`, which refuses `javascript:`. Write `@@` for an `@`, and `{{-- --}}` for a comment.

## API

`use coil::prelude::*;` brings in all of this, apart from what is written with `coil::`. Every handler is `pub fn name(ctx: &mut Ctx) -> Reply`, and `Reply` is `Result<Response, Error>`.

```rust
coil::routes! {                                   // in src/main.rs; the first route that fits wins
    get  "/posts"               => posts::index;
    post "/posts"               => posts::store, [Auth];      // only for those logged in; others go to /login
    get  "/posts/{post}"        => posts::show;
    post "/hooks/pay"           => hooks::pay, [NoCsrf];      // also: [Guest]
}

ctx.param_id("post")?                             // i64, or a 404
ctx.request.param("code")                         // Option<&str>: a route's {code} as text
ctx.request.query("page")                         // Option<&str>
ctx.request.input("title")                        // Option<String>: from the form, or else the query
ctx.user_id()                                     // Option<i64>
let mut db = ctx.db()?;                           // a connection; pass it as `&mut db`

ctx.session.get("name")                           // Option<&str>; text only, and the visitor can read it
ctx.session.put("name", &name);  ctx.session.forget("name");
ctx.session.flash("notice", "Post created.");     // for the next page only; the layout shows "notice"
ctx.session.log_in(user.id)?;  ctx.session.log_out()?;
ctx.intended("/")                                 // Response: to the page that asked for the login, or else "/"
hash_password(&password)?                         // String, to store
check_password(&password, &user.password)         // bool

let mut form = Form::new(&ctx.request).required("title").max("title", 200);
// Rules: required, min, max (characters), email, integer, same(field, other), one_of(field, &["a", "b"])
form.get("title")                                 // &str, trimmed; "" if it wasn't sent
form.old("title")                                 // the same for value="..", but never a password
form.fail("title", "That title is taken.");       // an error of your own
form.fails()                                      // show the page again `.with_status(422)`
Form::new(&ctx.request).fill("title", &post.title)  // starting values, for an edit page

Response::html(views::posts_show(..))  Response::redirect("/posts")  Response::text("..")  Response::json(text)
coil::json_string("a \"b\"")                      // text as a JSON string, quotes included
Err(Error::NotFound)  Err(Error::Forbidden)  Err(Error::BadRequest(String::from("..")))
```

Models. Columns that aren't in the struct, such as `created_at`, are left alone. Fields are `i64`, `String`, `bool`, or an `Option` of one.

```rust
coil::model! {
    #[table = "posts"]
    pub struct Post { pub id: i64, pub user_id: Option<i64>, pub title: String, pub is_draft: bool }
}

Post::find(&mut db, id)?.ok_or(Error::NotFound)?
Post::query().filter("user_id", "=", user_id.into()).order_by_desc("id").limit(50).get(&mut db)?   // Vec<Post>
// .first(&mut db)? is an Option<Post>, .count(&mut db)? an i64. Filters add up with AND.
let post = Post::create(&mut db, &[("title", form.get("title").into()), ("is_draft", false.into())])?;
Post::update(&mut db, id, &[("title", title.into())])?;   Post::delete(&mut db, id)?;
```

For other SQL, such as joins and sums. The text has to be in the source code, and values go in with `bind`:

```rust
let mut sql = Sql::new("UPDATE posts SET views = views + 1 WHERE id = ");
sql.bind(id.into());
sql.push(" RETURNING views");
let rows = db.query(&sql)?;                       // Vec<Row>; row.int("views")?, row.text("..")?, row.bool("..")?
db.execute(&sql)?;                                // the number of rows, if you don't need them
db.transaction(|db| { db.execute(&one)?; db.execute(&two) })?;
```

To refuse a duplicate, rely on a UNIQUE constraint: the `DbError` then has `code == "23505"`.

Tests. `App::new(routes()).handle(Request::new(Method::Get, "/posts"))` gives a `Response` with no server. A request can have `.with_form(&[("title", "Hi")])` and `.with_header("cookie", ..)`. A post needs the cookie and the `_token` of an earlier page. The database of `COIL_DATABASE_URL` is used, if it is set.
