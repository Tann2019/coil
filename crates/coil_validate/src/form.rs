//! The builder that checks a request's fields.

use crate::checks::{characters, is_email, is_integer, is_secret, length, words};
use crate::errors::Errors;
use coil_http::Request;

/// The longest value of a field, in bytes. A longer one is dropped, and counts as an error.
pub const MAX_VALUE: usize = 256 * 1024;

/// The longest name of a field, in bytes. A field with a longer one is ignored.
const MAX_NAME: usize = 100;
/// `coil_http` gives at most 200 from the form and 200 from the query.
const MAX_FIELDS: usize = 400;

/// A request's fields, and what is wrong with them. Each rule adds at most one error, and a field keeps its first.
///
/// The rules but `required` and `same` pass a field that is empty or missing, so an optional field needs no more than its
/// other rules.
#[derive(Clone)]
pub struct Form {
    values: Vec<(String, String)>,
    errors: Errors,
}

impl Form {
    /// Takes the fields of the form, and then of the query. The first one of each name counts.
    pub fn new(request: &Request) -> Form {
        let mut form = Form { values: Vec::new(), errors: Errors::default() };
        for (name, value) in request.form() {
            form.take(&name, &value);
        }
        for (name, value) in &request.query {
            form.take(name, value);
        }
        form
    }

    fn take(&mut self, name: &str, value: &str) {
        if name.len() > MAX_NAME || self.values.len() >= MAX_FIELDS || self.has(name) {
            return;
        }
        if value.len() > MAX_VALUE {
            self.errors.add(name, &format!("The {} is too long.", words(name)));
            self.set(name, "");
        } else if value.contains('\0') {
            // No keyboard types it, and Postgres can't store it.
            self.errors.add(name, &format!("The {} has a character that can't be stored.", words(name)));
            self.set(name, "");
        } else {
            self.set(name, value);
        }
    }

    /// A password stays as it is, so it is the same as the `Request::input` that a handler may hash.
    fn set(&mut self, name: &str, value: &str) {
        let value = if is_secret(name) { value } else { value.trim() };
        self.values.push((String::from(name), String::from(value)));
    }

    /// Sets a value for a field that the request didn't send, as for a page that edits something. It adds no error.
    pub fn fill(mut self, field: &'static str, value: &str) -> Form {
        if !self.has(field) {
            self.set(field, value);
        }
        self
    }

    /// The field has to have more than spaces.
    pub fn required(mut self, field: &'static str) -> Form {
        if self.get(field).trim().is_empty() {
            self.errors.add(field, &format!("The {} is required.", words(field)));
        }
        self
    }

    /// At most `count` characters.
    pub fn max(mut self, field: &'static str, count: usize) -> Form {
        if length(self.get(field)) > count {
            self.errors.add(field, &format!("The {} can't be longer than {}.", words(field), characters(count)));
        }
        self
    }

    /// At least `count` characters.
    pub fn min(mut self, field: &'static str, count: usize) -> Form {
        let length = length(self.get(field));
        if length > 0 && length < count {
            self.errors.add(field, &format!("The {} needs at least {}.", words(field), characters(count)));
        }
        self
    }

    /// An address such as `name@example.com`, in ASCII.
    pub fn email(mut self, field: &'static str) -> Form {
        let value = self.get(field);
        if !value.is_empty() && !is_email(value) {
            self.errors.add(field, &format!("The {} needs to be an email address, like name@example.com.", words(field)));
        }
        self
    }

    /// The same value as another field, such as a password that is typed twice. It also fails if only one is empty.
    pub fn same(mut self, field: &'static str, other: &'static str) -> Form {
        if self.get(field) != self.get(other) {
            self.errors.add(field, &format!("The {} doesn't match the {}.", words(field), words(other)));
        }
        self
    }

    /// One of these values, exactly.
    pub fn one_of(mut self, field: &'static str, allowed: &[&str]) -> Form {
        let value = self.get(field);
        let mut is_right = value.is_empty();
        for choice in allowed {
            if *choice == value {
                is_right = true;
            }
        }
        if !is_right {
            self.errors.add(field, &format!("Choose one of the options for the {}.", words(field)));
        }
        self
    }

    /// A whole number that fits in an `i64`.
    pub fn integer(mut self, field: &'static str) -> Form {
        let value = self.get(field);
        if !value.is_empty() && !is_integer(value) {
            self.errors.add(field, &format!("The {} needs to be a whole number.", words(field)));
        }
        self
    }

    /// A field's value, or "" if it is absent. It has no spaces around it, but for a password's or a token's.
    ///
    /// To fill in a page's form again, use `old`, which never gives a password.
    pub fn get(&self, field: &str) -> &str {
        for (name, value) in &self.values {
            if name.as_str() == field {
                return value.as_str();
            }
        }
        ""
    }

    /// What to fill in a page's form with: `get`, but "" for any field whose name contains "password" or "_token".
    pub fn old(&self, field: &str) -> &str {
        if is_secret(field) { "" } else { self.get(field) }
    }

    pub fn fails(&self) -> bool {
        !self.errors.is_empty()
    }

    pub fn errors(&self) -> &Errors {
        &self.errors
    }

    /// Adds an error that only the handler can find, such as a name that is taken. An earlier one of the field stays.
    pub fn fail(&mut self, field: &'static str, message: &str) {
        self.errors.add(field, message);
    }

    fn has(&self, field: &str) -> bool {
        for (name, _) in &self.values {
            if name.as_str() == field {
                return true;
            }
        }
        false
    }
}
