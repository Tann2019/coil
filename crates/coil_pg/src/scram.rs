//! The client's side of SCRAM-SHA-256, from RFC 5802 and RFC 7677.

use crate::error::DbError;
use coil_crypto::{base64, hmac_sha256, pbkdf2_sha256, same_bytes, sha256, unbase64};

pub(crate) const MECHANISM: &str = "SCRAM-SHA-256";

/// The RFC's least number of rounds. With fewer, a false server could guess the password from our proof more easily.
const MIN_ROUNDS: u32 = 4096;
/// A server that asks for more would keep this thread busy for too long.
const MAX_ROUNDS: u32 = 1_000_000;

pub(crate) struct Scram {
    password: String,
    nonce: String,
    /// The first message without its `n,,`, which says that there is no channel binding.
    first: String,
    /// What the server has to send, once our own proof is made.
    signature: Option<[u8; 32]>,
    is_done: bool,
}

fn failed(message: &str) -> DbError {
    DbError::new("28000", &format!("SCRAM authentication failed: {message}"))
}

impl Scram {
    /// Postgres takes the user from the startup message and ignores this one.
    ///
    /// The password is used as it is. So one that SASLprep would change, which takes characters beyond ASCII, may fail.
    pub(crate) fn new(user: &str, password: &str, nonce: &str) -> Scram {
        Scram {
            password: String::from(password),
            nonce: String::from(nonce),
            first: format!("n={user},r={nonce}"),
            signature: None,
            is_done: false,
        }
    }

    pub(crate) fn first_message(&self) -> String {
        format!("n,,{}", self.first)
    }

    /// Answers the server's `r=<nonce>,s=<salt>,i=<rounds>` with a proof that we know the password.
    pub(crate) fn answer(&mut self, challenge: &str) -> Result<String, DbError> {
        if self.signature.is_some() {
            return Err(failed("the server sent a second challenge"));
        }
        let mut parts = challenge.split(',');
        let nonce = field(parts.next(), "r=");
        let salt = field(parts.next(), "s=");
        let rounds = field(parts.next(), "i=");
        let (Some(nonce), Some(salt), Some(rounds)) = (nonce, salt, rounds) else {
            return Err(failed("the server's challenge can't be read"));
        };
        if !nonce.starts_with(self.nonce.as_str()) || nonce.len() == self.nonce.len() {
            return Err(failed("the server's nonce doesn't extend ours"));
        }
        let Some(salt) = unbase64(salt) else {
            return Err(failed("the server's salt is not base64"));
        };
        let rounds = match rounds.parse::<u32>() {
            Ok(rounds) if rounds >= MIN_ROUNDS && rounds <= MAX_ROUNDS => rounds,
            _ => return Err(failed("the server's number of rounds is not from 4096 to 1000000")),
        };

        let salted = pbkdf2_sha256(self.password.as_bytes(), &salt, rounds);
        let client_key = hmac_sha256(&salted, b"Client Key");
        let server_key = hmac_sha256(&salted, b"Server Key");
        // "biws" is "n,," in base64.
        let last = format!("c=biws,r={nonce}");
        let signed = format!("{},{challenge},{last}", self.first);
        let mask = hmac_sha256(&sha256(&client_key), signed.as_bytes());
        let mut proof = Vec::new();
        for (key, mask) in client_key.iter().zip(mask.iter()) {
            proof.push(*key ^ *mask);
        }
        self.signature = Some(hmac_sha256(&server_key, signed.as_bytes()));
        Ok(format!("{last},p={}", base64(&proof)))
    }

    /// Checks by the server's `v=<signature>` that it knows the password's keys too.
    pub(crate) fn check(&mut self, last: &str) -> Result<(), DbError> {
        let given = field(last.split(',').next(), "v=");
        let (Some(wanted), Some(given)) = (&self.signature, given) else {
            return Err(failed("the server sent no signature"));
        };
        let is_right = match unbase64(given) {
            Some(given) => same_bytes(&given, wanted),
            None => false,
        };
        if !is_right {
            return Err(failed("the server's signature is wrong, so it doesn't know this password"));
        }
        self.is_done = true;
        Ok(())
    }

    /// Whether the server has proved itself.
    pub(crate) fn is_done(&self) -> bool {
        self.is_done
    }
}

fn field<'a>(part: Option<&'a str>, name: &str) -> Option<&'a str> {
    part?.strip_prefix(name)
}
