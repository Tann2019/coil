//! HTTP for Coil: requests, responses, parsing, cookies and forms. See docs/ARCHITECTURE.md.
//!
//! Nothing here does IO, and nothing here panics, whatever a client sends.

mod encoding;
mod method;
mod parse;
mod request;
mod response;

pub use encoding::{decode_component, decode_path, encode_component, encode_path, encode_pairs, parse_pairs, MAX_PAIRS};
pub use method::Method;
pub use parse::{parse_head, Head, MAX_BODY, MAX_HEAD, MAX_HEADERS};
pub use request::Request;
pub use response::{reason, write_response, Response};

/// Names and values in the order that they came. Its length is always limited.
pub type Pairs = Vec<(String, String)>;
