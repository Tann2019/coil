//! Form validation. See docs/ARCHITECTURE.md.
//!
//! ```
//! # use coil_validate::Form;
//! # use coil_http::{Method, Request};
//! # let request = Request::new(Method::Post, "/posts");
//! let form = Form::new(&request).required("title").max("title", 100).required("email").email("email");
//! if form.fails() {
//!     // Show the page again, with `form.errors().first("title")` and `form.old("title")`.
//! }
//! ```

mod checks;
mod errors;
mod form;

pub use errors::Errors;
pub use form::{Form, MAX_VALUE};
