//! Coil, a web framework for Rattle in the style of Laravel. See docs/ARCHITECTURE.md.
//!
//! An app names its routes with `routes!`, and its `main` is `App::new(routes()).run()`.

mod app;
mod command;
mod ctx;
mod error;
mod files;
mod json;
mod pages;
mod route;
mod server;
mod url;
#[cfg(not(feature = "rattle"))]
mod visitor;

pub use app::{After, App, Before, COOKIE, NOTICE, OnError};
pub use ctx::{Ctx, INTENDED, State, is_local};
pub use error::Error;
pub use json::json_string;
pub use route::{Guard, Handler, Reply, Route};
pub use server::Server;
pub use url::safe_url;
#[cfg(not(feature = "rattle"))]
pub use visitor::Visitor;

pub use coil_html::{Html, escape};
pub use coil_http::{Method, Pairs, Request, Response};
pub use coil_model::{Model, migrate, model};
pub use coil_pg::{Db, DbError, Pool, PoolGuard, Row, Sql, Value};
pub use coil_session::{Session, check_password, hash_password};
pub use coil_validate::{Errors, Form};

/// What most files of an app use.
pub mod prelude {
    pub use crate::{App, Ctx, Error, Guard, Reply, Route, routes};
    pub use crate::{Db, DbError, Errors, Form, Html, Method, Model, Request, Response, Session, Sql, Value, model};
    pub use crate::{check_password, escape, hash_password};
}
