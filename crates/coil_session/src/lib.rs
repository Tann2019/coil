//! Sessions in a signed cookie, flash data, CSRF tokens and password hashes. See docs/ARCHITECTURE.md.
//!
//! The server keeps nothing: the whole session is in the visitor's cookie, with an HMAC-SHA256 that only the holder of
//! the secret can make. So a visitor can't change it, but there are things that it can't do:
//!
//! - **It isn't secret.** The visitor, and anyone who gets the cookie, can read all that is in it.
//! - **It can't be revoked.** `log_out` only replaces the cookie in that browser. A copy that someone kept still works
//!   until it expires, and each response renews a copy that is in use. To end one early, keep a counter in the user's
//!   row, put it in the session at login, and compare the two on each request. A new secret ends every session.
//! - **It can be replayed.** A visitor can send an older cookie of their own, and get back what was in it, so don't keep
//!   a balance or a count of failed attempts here.
//! - **It is small.** What doesn't fit in 4 KB is left out, as `Session::to_cookie` says.

mod cookie;
mod password;
mod session;

pub use cookie::{LIFETIME, MAX_COOKIE, MIN_SECRET};
pub use password::{MAX_PASSWORD, MAX_ROUNDS, ROUNDS, check_password, hash_password, hash_password_with_rounds};
pub use session::Session;
