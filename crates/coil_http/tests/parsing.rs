//! What `parse_head` accepts and refuses.

use coil_http::{Head, MAX_BODY, MAX_HEAD, Method, Request, parse_head};

fn done(text: &str) -> (Request, usize, usize) {
    match parse_head(text.as_bytes()) {
        Head::Done { request, head_len, body_len } => (request, head_len, body_len),
        other => panic!("{text:?} gave {other:?}"),
    }
}

fn bad(bytes: &[u8]) -> u16 {
    match parse_head(bytes) {
        Head::Bad(code) => code,
        other => panic!("{:?} gave {other:?}", String::from_utf8_lossy(bytes)),
    }
}

/// The answer to a request with these header lines, which each end in CR LF.
fn bad_headers(lines: &str) -> u16 {
    bad(format!("GET / HTTP/1.1\r\nHost: a\r\n{lines}\r\n").as_bytes())
}

#[test]
fn reads_a_request() {
    let head = "POST /posts/caf%C3%A9?a=1&b=x+y HTTP/1.1\r\nHost: a\r\nX-Thing: \t two words \t\r\nEmpty:\r\n\
                Content-Length: 4\r\n\r\n";
    let (request, head_len, body_len) = done(&format!("{head}bodyGET /next"));
    assert_eq!((head_len, body_len), (head.len(), 4));
    assert_eq!(request.method, Method::Post);
    assert_eq!(request.path, "/posts/café");
    assert_eq!(request.query("b"), Some("x y"));
    assert_eq!(request.header("x-thing"), Some("two words"));
    assert_eq!(request.header("empty"), Some(""));
    assert!(request.headers.iter().all(|(name, _)| *name == name.to_ascii_lowercase()));
    assert!(request.body.is_empty());
}

#[test]
fn every_prefix_is_partial() {
    let head = b"GET /a?b=c HTTP/1.1\r\nHost: a\r\nCookie: a=b; c=d\r\n\r\n";
    for end in 0..head.len() {
        assert_eq!(parse_head(&head[..end]), Head::Partial, "{end}");
    }
    assert!(matches!(parse_head(head), Head::Done { .. }));
}

#[test]
fn refuses_bad_first_lines() {
    let lines = [
        "", " ", "GET", "GET /", "GET  / HTTP/1.1", "GET / HTTP/1.1 ", " GET / HTTP/1.1", "GET / a HTTP/1.1",
        "GET\t/ HTTP/1.1", "GET / http/1.1", "GET / HTTP/1.1x", "GET / HTTP/11", "GET / HTTP/+1.1", "GET / FTP/1.1",
        "G@T / HTTP/1.1", " / HTTP/1.1", "GET a HTTP/1.1", "GET http://a/ HTTP/1.1", "GET * HTTP/1.1",
        "OPTIONS * HTTP/1.1", "GET /a#b HTTP/1.1", "GET /é HTTP/1.1", "GET /%zz HTTP/1.1", "GET /% HTTP/1.1",
        "GET /%00 HTTP/1.1", "GET /%0d%0a HTTP/1.1", "GET /%ff HTTP/1.1", "GET /a%2Fb HTTP/1.1",
    ];
    for line in lines {
        assert_eq!(bad(format!("{line}\r\nHost: a\r\n\r\n").as_bytes()), 400, "{line:?}");
    }
}

#[test]
fn tells_unknown_methods_and_versions_apart() {
    assert_eq!(bad(b"BREW / HTTP/1.1\r\nHost: a\r\n\r\n"), 501);
    assert_eq!(bad(b"get / HTTP/1.1\r\nHost: a\r\n\r\n"), 501);
    assert_eq!(bad(b"GET / HTTP/2.0\r\nHost: a\r\n\r\n"), 505);
    assert_eq!(bad(b"GET / HTTP/1.2\r\nHost: a\r\n\r\n"), 505);
    assert_eq!(bad(b"GET / HTTP/3\r\nHost: a\r\n\r\n"), 505);
}

#[test]
fn refuses_lone_ends_of_lines() {
    let texts = [
        "GET / HTTP/1.1\nHost: a\n\n",
        "GET / HTTP/1.1\r\nHost: a\n\r\n",
        "GET / HTTP/1.1\r\nHost: a\r\n\n",
        "GET / HTTP/1.1\r\nHost: a\r\rX: b\r\n\r\n",
        "GET / HTTP/1.1\r\nHost: a\rX: b\r\n\r\n",
        "GET / HTTP/1.1\r\nHost: a\r\n\r\r\n",
        "GET / HTTP/1.1\r\nX: a\nTransfer-Encoding: chunked\r\nHost: a\r\n\r\n",
        "\r\nGET / HTTP/1.1\r\nHost: a\r\n\r\n",
        "\nGET / HTTP/1.1\r\nHost: a\r\n\r\n",
        // It doesn't wait for the rest.
        "GET / HTTP/1.1\n",
    ];
    for text in texts {
        assert_eq!(bad(text.as_bytes()), 400, "{text:?}");
    }
}

#[test]
fn refuses_bad_headers() {
    let cases = [
        "X : a\r\n", "X\t: a\r\n", " X: a\r\n", "X: a\r\n folded\r\n", "X: a\r\n\tfolded\r\n", "X: a\r\n \r\n",
        "no colon\r\n", ": a\r\n", "X Y: a\r\n", "X(: a\r\n", "X: a\0b\r\n", "X: a\x07b\r\n", "X: a\x7f\r\n",
        "X\0: a\r\n", "é: a\r\n", "Host: b\r\n", "Host: a\r\n",
    ];
    for lines in cases {
        assert_eq!(bad_headers(lines), 400, "{lines:?}");
    }
}

#[test]
fn replaces_bytes_that_are_not_text() {
    let mut bytes = b"GET / HTTP/1.1\r\nHost: a\r\nReferer: /caf\xe9\r\n\r\n".to_vec();
    match parse_head(&bytes) {
        Head::Done { request, .. } => assert_eq!(request.header("referer"), Some("/caf\u{FFFD}")),
        other => panic!("{other:?}"),
    }
    bytes[4] = 0xe9;
    assert_eq!(bad(&bytes), 400);
}

#[test]
fn asks_for_one_host_unless_the_client_is_old() {
    assert_eq!(bad(b"GET / HTTP/1.1\r\n\r\n"), 400);
    let (request, ..) = done("GET / HTTP/1.0\r\nConnection: keep-alive\r\n\r\n");
    assert_eq!(request.headers, vec![("connection".to_string(), "close".to_string())]);
    assert_eq!(bad(b"GET / HTTP/1.0\r\nHost: a\r\nHost: a\r\n\r\n"), 400);
}

#[test]
fn reads_the_length_strictly() {
    for (value, length) in [("0", 0), ("7", 7), (" 7 ", 7), ("007", 7), ("1048576", MAX_BODY)] {
        let (_, _, body_len) = done(&format!("POST / HTTP/1.1\r\nHost: a\r\nContent-Length: {value}\r\n\r\n"));
        assert_eq!(body_len, length);
    }
    for value in ["", " ", "+5", "-5", "5a", "0x5", "5 5", "5,5", "5, 5", "5.0", "٥"] {
        assert_eq!(bad_headers(&format!("Content-Length: {value}\r\n")), 400, "{value:?}");
    }
    for value in ["1048577", "18446744073709551615", "18446744073709551616", "99999999999999999999999999999999"] {
        assert_eq!(bad_headers(&format!("Content-Length: {value}\r\n")), 413, "{value:?}");
    }
    let (_, _, body_len) = done("POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 5\r\ncontent-length: 5\r\n\r\n");
    assert_eq!(body_len, 5);
    assert_eq!(bad_headers("Content-Length: 5\r\nContent-Length: 6\r\n"), 400);
    assert_eq!(bad_headers("Content-Length: 5\r\nContent-Length: 05\r\n"), 400);
    assert_eq!(bad_headers("Content-Length: 5\r\nX: y\r\nContent-Length: +5\r\n"), 400);
}

#[test]
fn refuses_transfer_encodings() {
    let cases = [
        "Transfer-Encoding: chunked\r\n",
        "transfer-encoding: identity\r\n",
        "TRANSFER-ENCODING:\r\n",
        "Content-Length: 5\r\nTransfer-Encoding: chunked\r\n",
        "Transfer-Encoding: chunked\r\nContent-Length: 5\r\n",
    ];
    for lines in cases {
        assert_eq!(bad_headers(lines), 501, "{lines:?}");
    }
    assert_eq!(bad_headers("Transfer-Encoding : chunked\r\n"), 400);
}

#[test]
fn limits_the_head() {
    let frame = "GET / HTTP/1.1\r\nHost: a\r\nX: \r\n\r\n".len();
    let padded = |count: usize| format!("GET / HTTP/1.1\r\nHost: a\r\nX: {}\r\n\r\n", "a".repeat(count - frame));
    let (_, head_len, _) = done(&padded(MAX_HEAD));
    assert_eq!(head_len, MAX_HEAD);
    assert_eq!(bad(padded(MAX_HEAD + 1).as_bytes()), 431);
    assert_eq!(bad(&b"a".repeat(MAX_HEAD + 1)), 431);

    let many = |count: usize| format!("GET / HTTP/1.1\r\nHost: a\r\n{}\r\n", "X: y\r\n".repeat(count - 1));
    assert_eq!(done(&many(100)).0.headers.len(), 100);
    assert_eq!(bad(many(101).as_bytes()), 431);
}

#[test]
fn limits_the_query() {
    let (request, ..) = done(&format!("GET /?{} HTTP/1.1\r\nHost: a\r\n\r\n", "a=1&".repeat(300)));
    assert_eq!(request.query.len(), 200);
}

/// A small generator with a fixed seed, so that a failure comes back.
struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, limit: usize) -> usize {
        (self.next() % limit.max(1) as u64) as usize
    }
}

const PIECES: [&[u8]; 22] = [
    b"\r\n",
    b"\n",
    b"\r",
    b"\r\n\r\n",
    b"\0",
    b" ",
    b"\t",
    b":",
    b"%",
    b"%2",
    b"%FF",
    b"%00",
    b"?",
    b"&",
    b"=",
    b"\xff\xfe",
    b"Content-Length: 5\r\n",
    b"Content-Length: 99999999999999999999\r\n",
    b"Transfer-Encoding: chunked\r\n",
    b"HTTP/1.1",
    b"/",
    b"\xf0\x9f",
];

/// Changes a request in a way that a parser may get wrong.
fn mutate(bytes: &mut Vec<u8>, random: &mut Xorshift) {
    let at = random.below(bytes.len() + 1);
    match random.below(6) {
        0 if at < bytes.len() => bytes[at] = random.next() as u8,
        1 if at < bytes.len() => {
            bytes.remove(at);
        }
        2 => {
            let piece = PIECES[random.below(PIECES.len())];
            bytes.splice(at..at, piece.iter().copied());
        }
        3 => bytes.truncate(at),
        4 => {
            let copied = bytes[at..bytes.len().min(at + 40)].to_vec();
            let to = random.below(bytes.len() + 1);
            bytes.splice(to..to, copied);
        }
        _ if at < bytes.len() => bytes[at] ^= 1 << random.below(8),
        _ => {}
    }
}

fn check_done(bytes: &[u8], request: &Request, head_len: usize, body_len: usize) {
    assert!(head_len <= bytes.len() && bytes[..head_len].ends_with(b"\r\n\r\n"));
    assert!(body_len <= MAX_BODY);
    assert!(request.path.starts_with('/') && !request.path.contains(|c: char| c < ' ' || c == '\x7f'));
    for (name, value) in &request.headers {
        assert!(!name.is_empty() && !name.contains([' ', '\t', ':', '\r', '\n']));
        assert!(!value.contains(['\r', '\n', '\0']));
        assert_ne!(name, "transfer-encoding");
    }
    // What comes after the head changes nothing.
    let same = Head::Done { request: request.clone(), head_len, body_len };
    assert_eq!(parse_head(&bytes[..head_len]), same);
    let _ = (request.cookie("a"), request.form(), request.input("x"));
}

#[test]
fn survives_a_hundred_thousand_mutated_requests() {
    let seeds: [&[u8]; 4] = [
        b"GET / HTTP/1.1\r\nHost: a\r\n\r\n",
        b"POST /posts/1?x=%41&y=+ HTTP/1.1\r\nHost: a\r\nContent-Length: 5\r\nCookie: a=b; c=\"d\"\r\n\r\na=%20",
        b"PUT /caf%C3%A9 HTTP/1.0\r\nX: 1\r\nX: 2\r\nConnection: keep-alive\r\n\r\n",
        b"DELETE /a/b/c HTTP/1.1\r\nhost:a\r\ncontent-length:0\r\naccept: */*\r\n\r\nGET / HTTP/1.1\r\n",
    ];
    let mut random = Xorshift(0x9E37_79B9_7F4A_7C15);
    let (mut partial, mut refused, mut accepted) = (0, 0, 0);
    for round in 0..100_000 {
        let mut bytes = seeds[round % seeds.len()].to_vec();
        for _ in 0..=random.below(4) {
            mutate(&mut bytes, &mut random);
        }
        match parse_head(&bytes) {
            Head::Partial => partial += 1,
            Head::Bad(code) => {
                assert!([400, 413, 431, 501, 505].contains(&code), "{code}");
                refused += 1;
            }
            Head::Done { request, head_len, body_len } => {
                check_done(&bytes, &request, head_len, body_len);
                accepted += 1;
            }
        }
    }
    // Each kind of answer came up often, so the mutations are neither too mild nor too wild.
    assert!(partial > 5_000 && refused > 5_000 && accepted > 5_000, "{partial} {refused} {accepted}");
}

#[test]
fn survives_noise() {
    let mut random = Xorshift(42);
    for length in 0..2_000 {
        let bytes: Vec<u8> = (0..length).map(|_| random.next() as u8).collect();
        assert!(!matches!(parse_head(&bytes), Head::Done { .. }));
    }
}
