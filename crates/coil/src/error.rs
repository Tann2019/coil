//! What can go wrong in a handler.

use coil_pg::DbError;
use std::fmt;
use std::io;

#[derive(Debug)]
pub enum Error {
    NotFound,
    Forbidden,
    /// The visitor sees this message.
    BadRequest(String),
    /// The log gets the details, and the visitor doesn't.
    Db(DbError),
    /// The log gets this message, and the visitor doesn't.
    Internal(String),
}

impl Error {
    /// The status of the page that it becomes.
    pub fn status(&self) -> u16 {
        match self {
            Error::NotFound => 404,
            Error::Forbidden => 403,
            Error::BadRequest(_) => 400,
            // Postgres can't take the data, such as a number that is too large.
            Error::Db(error) if error.code.starts_with("22") => 400,
            Error::Db(_) | Error::Internal(_) => 500,
        }
    }

    /// What the visitor may read, besides the status.
    pub(crate) fn message(&self) -> &str {
        match self {
            Error::BadRequest(message) => message.as_str(),
            _ => "",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotFound => f.write_str("not found"),
            Error::Forbidden => f.write_str("forbidden"),
            Error::BadRequest(message) => write!(f, "bad request: {message}"),
            Error::Db(error) => write!(f, "database error {}: {}", error.code, error.message),
            Error::Internal(message) => write!(f, "internal error: {message}"),
        }
    }
}

impl From<DbError> for Error {
    fn from(error: DbError) -> Error {
        Error::Db(error)
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Internal(error.to_string())
    }
}
