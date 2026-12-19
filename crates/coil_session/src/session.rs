//! What a session holds.

use crate::cookie;
use std::io;

const TOKEN_BYTES: usize = 32;

/// What one visitor's cookie says. `start` reads it, and `to_cookie` writes it for the response.
#[derive(Clone)]
pub struct Session {
    pub(crate) user_id: Option<i64>,
    /// In hex.
    pub(crate) token: String,
    pub(crate) values: Vec<(String, String)>,
    /// What the previous request flashed. It isn't written again.
    pub(crate) flashed: Vec<(String, String)>,
    /// What this request flashed, for the next one.
    pub(crate) to_flash: Vec<(String, String)>,
}

impl Session {
    /// Reads the request's cookie. A missing, altered or expired one quietly gives a new session. `now` is in seconds
    /// since 1970. It fails only if the secret is under 32 bytes, or if Linux gives no random bytes.
    pub fn start(cookie: Option<&str>, secret: &[u8], now: u64) -> io::Result<Session> {
        cookie::check_secret(secret)?;
        if let Some(text) = cookie {
            if let Some(session) = cookie::read(text, secret, now) {
                return Ok(session);
            }
        }
        Ok(Session {
            user_id: None,
            token: new_token()?,
            values: Vec::new(),
            flashed: Vec::new(),
            to_flash: Vec::new(),
        })
    }

    /// The cookie's value, which lasts for 7 days from `now`. It uses only letters, digits, `-`, `_` and `.`.
    ///
    /// The user and the token always fit. Then come the values in the order that they were first put, and then the flash
    /// data. Each that would take the cookie over its limit is left out, and the next request doesn't find it. So treat
    /// a missing value as the safe case, and keep anything large in the database. `fits` says whether all of it fits.
    ///
    /// It is empty if the secret is under 32 bytes, so a bad secret can't sign anything.
    pub fn to_cookie(&self, secret: &[u8], now: u64) -> String {
        cookie::write(self, secret, now)
    }

    /// Whether `to_cookie` has room for everything.
    pub fn fits(&self) -> bool {
        cookie::fits(self)
    }

    /// A value, or what the previous request flashed. The flash data comes first if both have the key.
    pub fn get(&self, key: &str) -> Option<&str> {
        match find(&self.flashed, key) {
            Some(value) => Some(value),
            None => find(&self.values, key),
        }
    }

    /// Sets a value. It also replaces any flash data with that key.
    pub fn put(&mut self, key: &str, value: &str) {
        remove(&mut self.flashed, key);
        remove(&mut self.to_flash, key);
        set(&mut self.values, key, value);
    }

    /// Removes a value, and any flash data with that key.
    pub fn forget(&mut self, key: &str) {
        remove(&mut self.values, key);
        remove(&mut self.flashed, key);
        remove(&mut self.to_flash, key);
    }

    /// Removes everything, and the login too. The CSRF token stays, so forms that are open still work.
    pub fn clear(&mut self) {
        self.user_id = None;
        self.values.clear();
        self.flashed.clear();
        self.to_flash.clear();
    }

    /// Sets a value that only the next request's `get` finds. This request's doesn't.
    pub fn flash(&mut self, key: &str, value: &str) {
        set(&mut self.to_flash, key, value);
    }

    pub fn csrf_token(&self) -> &str {
        &self.token
    }

    /// Whether a form or a header gave this session's token.
    pub fn csrf_matches(&self, given: &str) -> bool {
        !self.token.is_empty() && coil_crypto::same_bytes(given.as_bytes(), self.token.as_bytes())
    }

    /// Picks a new CSRF token. The values stay. If it fails, the old token stays too.
    pub fn regenerate(&mut self) -> io::Result<()> {
        self.token = new_token()?;
        Ok(())
    }

    /// Who is logged in.
    pub fn user_id(&self) -> Option<i64> {
        self.user_id
    }

    /// Logs a user in, with a new CSRF token. The values stay, such as a basket. If it fails, nothing changes.
    pub fn log_in(&mut self, user_id: i64) -> io::Result<()> {
        self.regenerate()?;
        self.user_id = Some(user_id);
        Ok(())
    }

    /// Removes everything, and picks a new CSRF token. Even if it fails, nobody is logged in.
    pub fn log_out(&mut self) -> io::Result<()> {
        self.clear();
        self.regenerate()
    }
}

fn new_token() -> io::Result<String> {
    Ok(coil_crypto::hex(&coil_crypto::random_bytes(TOKEN_BYTES)?))
}

fn find<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    for (name, value) in pairs {
        if name.as_str() == key {
            return Some(value.as_str());
        }
    }
    None
}

fn set(pairs: &mut Vec<(String, String)>, key: &str, value: &str) {
    for (name, old) in pairs.iter_mut() {
        if name.as_str() == key {
            *old = String::from(value);
            return;
        }
    }
    pairs.push((String::from(key), String::from(value)));
}

fn remove(pairs: &mut Vec<(String, String)>, key: &str) {
    pairs.retain(|pair| pair.0.as_str() != key);
}
