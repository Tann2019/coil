//! What a handler gets, and what all requests share.

use crate::{Error, files};
use coil_http::{Request, Response};
use coil_pg::{Pool, PoolGuard};
use coil_session::Session;
use std::sync::Arc;

/// Where the session keeps the page that a visitor wanted before they had to log in. It is always one of this site.
pub const INTENDED: &str = "intended";

/// What every request shares.
pub struct State {
    pub(crate) secret: Vec<u8>,
    pub(crate) pool: Option<Pool>,
}

/// One request, with its session.
pub struct Ctx {
    pub request: Request,
    pub session: Session,
    pub app: Arc<State>,
}

impl Ctx {
    /// Takes a connection from the pool. It goes back when it is dropped.
    pub fn db(&self) -> Result<PoolGuard, Error> {
        match &self.app.pool {
            Some(pool) => Ok(pool.get()?),
            None => Err(Error::Internal("COIL_DATABASE_URL is not set".to_string())),
        }
    }

    /// The id in the route's `{name}`. Anything but a positive number is a 404.
    pub fn param_id(&self, name: &str) -> Result<i64, Error> {
        let text = self.request.param(name).ok_or(Error::NotFound)?;
        if !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(Error::NotFound);
        }
        match text.parse::<i64>() {
            Ok(id) if id > 0 => Ok(id),
            _ => Err(Error::NotFound),
        }
    }

    pub fn user_id(&self) -> Option<i64> {
        self.session.user_id()
    }

    /// After a login, sends the visitor to the page that asked for it, or else to `fallback`.
    pub fn intended(&mut self, fallback: &str) -> Response {
        let wanted = self.session.get(INTENDED).map(|path| path.to_string());
        self.session.forget(INTENDED);
        match wanted {
            Some(path) if is_local(&path) => Response::redirect(&path),
            _ => Response::redirect(fallback),
        }
    }

    /// Remembers this page for `intended`, if a browser can get it again.
    pub(crate) fn remember_page(&mut self) {
        let address = files::address_of(&self.request);
        // A session lives in a cookie, so it has no room for a long address.
        if self.request.method == coil_http::Method::Get && address.len() <= 1000 && is_local(&address) {
            self.session.put(INTENDED, &address);
        } else {
            self.session.forget(INTENDED);
        }
    }
}

/// Whether an address surely stays on this site. `//a.example` and `/\a.example` don't.
pub fn is_local(address: &str) -> bool {
    match address.strip_prefix('/') {
        Some(rest) => !rest.starts_with('/') && !rest.starts_with('\\') && !address.contains(|c: char| c < ' '),
        None => false,
    }
}

#[cfg(all(test, not(feature = "rattle")))]
mod tests {
    use super::is_local;

    #[test]
    fn knows_local_addresses() {
        for good in ["/", "/a", "/a?b=//c", "/a//b"] {
            assert!(is_local(good), "{good}");
        }
        for bad in ["", "a", "//a", "/\\a", "http://a", "\\a", "/\t/a", "/\n/a", "javascript:x"] {
            assert!(!is_local(bad), "{bad}");
        }
    }
}
