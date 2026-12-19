use std::error::Error;
use std::fmt;
use std::io;

/// An error from the server or from this client. Both use SQLSTATE codes, such as `23505` for a duplicate key.
///
/// The client's own are `08001` (can't connect), `08003` and `08006` (connection closed or lost), `08P01` (the server
/// broke the protocol), `22021` (a zero byte in the SQL), `22023` (bad connection URL), `28000` (authentication),
/// `53300` (no free connection), `54000` (too large), `0A000` (unsupported), `25001`, `25P01` and `40000`
/// (transactions), and for rows `42703` (no such column), `42804` (another type) and `22002` (unexpected NULL).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbError {
    pub code: String,
    pub message: String,
}

impl DbError {
    pub fn new(code: &str, message: &str) -> DbError {
        DbError { code: String::from(code), message: String::from(message) }
    }

    /// The server sent something that the protocol doesn't allow here.
    pub(crate) fn protocol(message: &str) -> DbError {
        DbError::new("08P01", message)
    }

    pub(crate) fn lost(error: &io::Error) -> DbError {
        if is_timeout(error) {
            return DbError::new("08006", "the database did not answer in time");
        }
        DbError::new("08006", &format!("lost the connection to the database: {error}"))
    }
}

/// Linux reports a socket's timeout as `WouldBlock`.
pub(crate) fn is_timeout(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (SQLSTATE {})", self.message, self.code)
    }
}

impl Error for DbError {}
