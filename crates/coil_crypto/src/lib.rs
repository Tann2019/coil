//! Hashes, encodings and random bytes, written from scratch. See docs/ARCHITECTURE.md.
//!
//! The tests check the hashes against the vectors of FIPS 180-4, RFC 4231 and RFC 7914.

mod encoding;
mod random;
mod sha256;

pub use encoding::{base64, hex, unbase64, unhex};
pub use random::random_bytes;
pub use sha256::{hmac_sha256, pbkdf2_sha256, sha256};

/// Whether two byte strings are equal. If their lengths are, this looks at every byte, so that the time it takes says
/// little about where they differ. That is a best effort, and not a guarantee: a compiler may still rewrite the loop.
/// It doesn't hide the lengths.
pub fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut difference = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        difference = std::hint::black_box(difference | (*x ^ *y));
    }
    difference == 0
}
