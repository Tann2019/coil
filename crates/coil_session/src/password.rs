//! Password hashes, as `pbkdf2-sha256$ROUNDS$SALT$HASH` with the last two in base64.

use coil_crypto::{base64, pbkdf2_sha256, random_bytes, same_bytes, unbase64};
use std::io;

/// The rounds of a new hash, in every build. A hash holds its own count, so a change here leaves the older ones valid.
pub const ROUNDS: u32 = 600_000;

/// `check_password` refuses a hash with more rounds than this, which would keep a thread busy for seconds.
pub const MAX_ROUNDS: u32 = 5_000_000;

/// The longest password, in bytes.
pub const MAX_PASSWORD: usize = 1024;

const NAME: &str = "pbkdf2-sha256";
const SALT_BYTES: usize = 16;
const HASH_BYTES: usize = 32;
/// Longer than any hash that we accept.
const MAX_HASH_TEXT: usize = 200;

/// Hashes a password for the database, with a new random salt. It takes a good part of a second, on purpose.
///
/// It fails if the password is empty or over 1024 bytes, so validate it first, or if Linux gives no random bytes.
pub fn hash_password(password: &str) -> io::Result<String> {
    hash_password_with_rounds(password, ROUNDS)
}

/// `hash_password` with a count of your own, for tests. A low count makes a hash that is quick to guess.
pub fn hash_password_with_rounds(password: &str, rounds: u32) -> io::Result<String> {
    if password.is_empty() || password.len() > MAX_PASSWORD {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "a password needs 1 to 1024 bytes"));
    }
    if rounds == 0 || rounds > MAX_ROUNDS {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the number of rounds is out of range"));
    }
    let salt = random_bytes(SALT_BYTES)?;
    let hash = pbkdf2_sha256(password.as_bytes(), &salt, rounds);
    let mut text = String::from(NAME);
    text.push('$');
    text.push_str(&rounds.to_string());
    text.push('$');
    text.push_str(&base64(&salt));
    text.push('$');
    text.push_str(&base64(&hash));
    Ok(text)
}

/// Whether this is the password of a hash from `hash_password`. A hash that is malformed matches nothing.
///
/// A malformed or empty hash gives its answer at once. So when no user has the given name, hash the password anyway, or
/// the time it takes tells a visitor which names exist.
///
/// As in any PBKDF2 with HMAC, NUL characters at the end of a password of up to 64 bytes don't count.
pub fn check_password(password: &str, hash: &str) -> bool {
    if password.is_empty() || password.len() > MAX_PASSWORD {
        return false;
    }
    match parse(hash) {
        Some((rounds, salt, expected)) => same_bytes(&pbkdf2_sha256(password.as_bytes(), &salt, rounds), &expected),
        None => false,
    }
}

/// The rounds, the salt and the hash.
fn parse(text: &str) -> Option<(u32, Vec<u8>, Vec<u8>)> {
    if text.len() > MAX_HASH_TEXT {
        return None;
    }
    let (name, rest) = text.split_once('$')?;
    let (rounds, rest) = rest.split_once('$')?;
    let (salt, hash) = rest.split_once('$')?;
    if name != NAME {
        return None;
    }
    let rounds = parse_rounds(rounds)?;
    let salt = unbase64(salt)?;
    let hash = unbase64(hash)?;
    if salt.len() != SALT_BYTES || hash.len() != HASH_BYTES {
        return None;
    }
    Some((rounds, salt, hash))
}

fn parse_rounds(text: &str) -> Option<u32> {
    for byte in text.bytes() {
        if !byte.is_ascii_digit() {
            return None;
        }
    }
    let rounds = text.parse::<u32>().ok()?;
    if rounds == 0 || rounds > MAX_ROUNDS { None } else { Some(rounds) }
}
