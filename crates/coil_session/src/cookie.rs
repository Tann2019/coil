//! The cookie's text: `v1.EXPIRY.PAYLOAD.SIGNATURE`.
//!
//! The expiry is in seconds since 1970, and the other two are in base64 with `-` and `_` and no padding. So no server or
//! browser has a reason to change a character. The signature covers all that comes before it.
//!
//! The payload is the token's 32 bytes, then the user (a 0, or a 1 and 8 bytes), and then the entries. Each entry is its
//! kind, its key and its value, and those two start with their length in 2 bytes. So whatever a key or a value holds, it
//! can't be read as another entry.

use crate::session::Session;
use coil_crypto::{base64, hex, hmac_sha256, same_bytes, unbase64, unhex};
use std::io;

/// How long a cookie lasts, in seconds. Use it as the cookie's `Max-Age` too.
pub const LIFETIME: u64 = 7 * 24 * 60 * 60;

/// The longest value of a cookie. Browsers allow 4,096 bytes with the name.
pub const MAX_COOKIE: usize = 4000;

/// The shortest secret, in bytes.
pub const MIN_SECRET: usize = 32;

const VERSION: &str = "v1";
/// Signed before the text, so that nothing else signed with the same secret can pass for a session.
const PURPOSE: &str = "coil session ";
/// In base64, this and the rest of the cookie are under `MAX_COOKIE`.
const MAX_PAYLOAD: usize = 2940;
const TOKEN_BYTES: usize = 32;

const VALUE: u8 = 1;
const FLASH: u8 = 2;

pub(crate) fn check_secret(secret: &[u8]) -> io::Result<()> {
    if secret.len() < MIN_SECRET {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the session secret needs at least 32 bytes"));
    }
    Ok(())
}

pub(crate) fn write(session: &Session, secret: &[u8], now: u64) -> String {
    if check_secret(secret).is_err() {
        return String::new();
    }
    let (payload, _) = write_payload(session);
    let mut text = String::from(VERSION);
    text.push('.');
    text.push_str(&now.saturating_add(LIFETIME).to_string());
    text.push('.');
    text.push_str(&to_cookie_base64(&payload));
    let signature = sign(&text, secret);
    text.push('.');
    text.push_str(&to_cookie_base64(&signature));
    text
}

pub(crate) fn fits(session: &Session) -> bool {
    write_payload(session).1
}

/// `None` if this isn't a cookie that `write` made with this secret, or if it has expired.
pub(crate) fn read(text: &str, secret: &[u8], now: u64) -> Option<Session> {
    if text.len() > MAX_COOKIE {
        return None;
    }
    let (signed, signature) = text.rsplit_once('.')?;
    if !same_bytes(&from_cookie_base64(signature)?, &sign(signed, secret)) {
        return None;
    }
    let (version, rest) = signed.split_once('.')?;
    let (expiry, payload) = rest.split_once('.')?;
    if version != VERSION || now >= expiry.parse::<u64>().ok()? {
        return None;
    }
    read_payload(&from_cookie_base64(payload)?)
}

fn sign(text: &str, secret: &[u8]) -> [u8; 32] {
    let mut message = String::from(PURPOSE);
    message.push_str(text);
    hmac_sha256(secret, message.as_bytes())
}

/// The payload, and whether every entry is in it.
fn write_payload(session: &Session) -> (Vec<u8>, bool) {
    let mut out = unhex(&session.token).unwrap_or_default();
    match session.user_id {
        None => out.push(0),
        Some(id) => {
            out.push(1);
            out.extend_from_slice(&id.to_be_bytes());
        }
    }
    let mut all = true;
    for (key, value) in &session.values {
        all &= write_entry(&mut out, VALUE, key, value);
    }
    for (key, value) in &session.to_flash {
        all &= write_entry(&mut out, FLASH, key, value);
    }
    (out, all)
}

/// Writes an entry if there is room for it, and says whether there was.
fn write_entry(out: &mut Vec<u8>, kind: u8, key: &str, value: &str) -> bool {
    let size = key.len().saturating_add(value.len()).saturating_add(5);
    if out.len().saturating_add(size) > MAX_PAYLOAD {
        return false;
    }
    out.push(kind);
    write_text(out, key);
    write_text(out, value);
    true
}

/// `text` is shorter than `MAX_PAYLOAD`, so its length fits in 2 bytes.
fn write_text(out: &mut Vec<u8>, text: &str) {
    out.extend_from_slice(&(text.len() as u16).to_be_bytes());
    out.extend_from_slice(text.as_bytes());
}

fn read_payload(bytes: &[u8]) -> Option<Session> {
    let mut at = 0usize;
    let token = hex(take(bytes, &mut at, TOKEN_BYTES)?);
    let user_id = match take_byte(bytes, &mut at)? {
        0 => None,
        1 => Some(take_id(bytes, &mut at)?),
        _ => return None,
    };
    let mut session = Session { user_id, token, values: Vec::new(), flashed: Vec::new(), to_flash: Vec::new() };
    while at < bytes.len() {
        let kind = take_byte(bytes, &mut at)?;
        let key = take_text(bytes, &mut at)?;
        let value = take_text(bytes, &mut at)?;
        match kind {
            VALUE => session.values.push((key, value)),
            FLASH => session.flashed.push((key, value)),
            _ => return None,
        }
    }
    Some(session)
}

fn take<'a>(bytes: &'a [u8], at: &mut usize, count: usize) -> Option<&'a [u8]> {
    let end = at.checked_add(count)?;
    let part = bytes.get(*at..end)?;
    *at = end;
    Some(part)
}

fn take_byte(bytes: &[u8], at: &mut usize) -> Option<u8> {
    take(bytes, at, 1)?.first().copied()
}

fn take_id(bytes: &[u8], at: &mut usize) -> Option<i64> {
    let mut id = 0u64;
    for byte in take(bytes, at, 8)? {
        id = (id << 8) | u64::from(*byte);
    }
    Some(id as i64)
}

fn take_text(bytes: &[u8], at: &mut usize) -> Option<String> {
    let high = take_byte(bytes, at)?;
    let low = take_byte(bytes, at)?;
    let part = take(bytes, at, usize::from(u16::from_be_bytes([high, low])))?;
    Some(String::from(std::str::from_utf8(part).ok()?))
}

fn to_cookie_base64(bytes: &[u8]) -> String {
    let mut text = String::new();
    for digit in base64(bytes).chars() {
        match digit {
            '+' => text.push('-'),
            '/' => text.push('_'),
            '=' => {}
            _ => text.push(digit),
        }
    }
    text
}

fn from_cookie_base64(text: &str) -> Option<Vec<u8>> {
    let mut standard = String::with_capacity(text.len().saturating_add(3));
    for digit in text.chars() {
        match digit {
            '-' => standard.push('+'),
            '_' => standard.push('/'),
            '+' | '/' | '=' => return None,
            _ => standard.push(digit),
        }
    }
    while standard.len() % 4 != 0 {
        standard.push('=');
    }
    unbase64(&standard)
}
