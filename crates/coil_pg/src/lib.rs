//! A Postgres client over plain TCP: the v3 wire protocol, safe SQL text, and a pool. See docs/ARCHITECTURE.md.
//!
//! - A value never becomes part of the SQL text. [`Sql`] holds the two apart, and they travel in separate messages.
//! - There is no TLS, so the server has to be on the same host or on a trusted network.
//! - The server's bytes aren't trusted either. A message that breaks the protocol gives a [`DbError`] and closes the
//!   connection.

mod db;
mod error;
mod pool;
mod protocol;
mod scram;
mod sql;
mod url;
mod value;

// Rattle checks code under a plain `cfg(test)`, and these tests use more of std than it has.
#[cfg(all(test, not(feature = "rattle")))]
mod tests;

pub use db::Db;
pub use error::DbError;
pub use pool::{Pool, PoolGuard};
pub use sql::Sql;
pub use value::{Row, Value};
