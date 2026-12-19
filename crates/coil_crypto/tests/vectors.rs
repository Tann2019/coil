//! The official vectors, and the edges around a block.

use coil_crypto::*;

fn hash(data: &[u8]) -> String {
    hex(&sha256(data))
}

#[test]
fn sha256_of_fips_180_4() {
    assert_eq!(hash(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(hash(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(
        hash(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert_eq!(
        hash(
            b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"
        ),
        "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1"
    );
    assert_eq!(
        hash(&vec![b'a'; 1_000_000]),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

/// The hash of the hashes of 0 to 199 zeros. Python's hashlib gave the answer.
#[test]
fn sha256_at_every_length_around_a_block() {
    let mut all = Vec::new();
    for length in 0..200 {
        all.extend_from_slice(&sha256(&vec![0u8; length]));
    }
    assert_eq!(hash(&all), "59e350876ff46da193f0d152dd874fa876d2020a80910c6b83b1537e21104a9f");
}

#[test]
fn hmac_of_rfc_4231() {
    let long = b"This is a test using a larger than block-size key and a larger than block-size data. \
The key needs to be hashed before being used by the HMAC algorithm.";
    let counting: Vec<u8> = (1..=25).collect();
    let cases: [(&[u8], &[u8], &str); 6] = [
        (&[0x0b; 20], b"Hi There", "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"),
        (
            b"Jefe",
            b"what do ya want for nothing?",
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
        ),
        (&[0xaa; 20], &[0xdd; 50], "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe"),
        (&counting, &[0xcd; 50], "82558a389a443c0ea4cc819899f2083a85f0faa3e578f8077a2e3ff46729665b"),
        (
            &[0xaa; 131],
            b"Test Using Larger Than Block-Size Key - Hash Key First",
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
        ),
        (&[0xaa; 131], long, "9b09ffa71b942fcb27635fbcd5b0e944bfdc63644f0713938a7f51535c3a35e2"),
    ];
    for (key, data, answer) in cases {
        assert_eq!(hex(&hmac_sha256(key, data)), answer);
    }
    // Case 5 gives only the first 16 bytes.
    let cut = hex(&hmac_sha256(&[0x0c; 20], b"Test With Truncation"));
    assert!(cut.starts_with("a3b6167473100ee06e0c796c2955552b"));
}

/// RFC 7914 gives 64 bytes of each, and ours are the first 32.
#[test]
fn pbkdf2_of_rfc_7914() {
    assert_eq!(
        hex(&pbkdf2_sha256(b"passwd", b"salt", 1)),
        "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc"
    );
    assert_eq!(
        hex(&pbkdf2_sha256(b"Password", b"NaCl", 80_000)),
        "4ddcd8f60b98be21830cee5ef22701f9641a4418d04c0414aeff08876b34ab56"
    );
}

#[test]
fn pbkdf2_counts_no_rounds_as_one() {
    assert_eq!(pbkdf2_sha256(b"p", b"s", 0), pbkdf2_sha256(b"p", b"s", 1));
}

#[test]
fn base64_of_rfc_4648() {
    let cases = [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ];
    for (plain, encoded) in cases {
        assert_eq!(base64(plain.as_bytes()), encoded);
        assert_eq!(unbase64(encoded).as_deref(), Some(plain.as_bytes()));
    }
}

#[test]
fn hex_of_rfc_4648() {
    assert_eq!(hex(b"foobar"), "666f6f626172");
    assert_eq!(unhex("666F6f626172").as_deref(), Some(&b"foobar"[..]));
    assert_eq!(unhex("").as_deref(), Some(&b""[..]));
}

#[test]
fn every_byte_survives_both_encodings() {
    let bytes: Vec<u8> = (0..=255).chain((0..=255).rev()).collect();
    for start in 0..4 {
        for end in bytes.len() - 4..=bytes.len() {
            let part = &bytes[start..end];
            assert_eq!(unhex(&hex(part)).as_deref(), Some(part));
            assert_eq!(unbase64(&base64(part)).as_deref(), Some(part));
        }
    }
}

#[test]
fn bad_encodings_are_refused() {
    for bad in ["a", "0g", "é", " 00", "0x00", "+1", "-1"] {
        assert_eq!(unhex(bad), None, "{bad:?}");
    }
    for bad in [
        "Z", "Zg", "Zg=", "Zm9vZg", "Z===", "====", "=Zg=", "Zg=a", "Zg==Zg==", "Zm8=Zm9v", "Zm9v\n", "Zh==", "Zm9=", "Zm9-",
        "Zm9_", "Z g=", "éé",
    ] {
        assert_eq!(unbase64(bad), None, "{bad:?}");
    }
}

#[test]
fn same_bytes_compares() {
    assert!(same_bytes(b"", b""));
    assert!(same_bytes(b"abc", b"abc"));
    for other in [&b"abd"[..], b"xbc", b"ab", b"abcd", b""] {
        assert!(!same_bytes(b"abc", other));
    }
    for bit in 0..8 {
        assert!(!same_bytes(&[0], &[1 << bit]));
    }
    // The differences of two bytes can't cancel.
    assert!(!same_bytes(&[1, 1], &[0, 0]));
}

#[test]
fn random_bytes_fill_and_differ() {
    for count in [0, 1, 16, 32, 257, 100_000] {
        assert_eq!(random_bytes(count).unwrap().len(), count);
    }
    let (a, b) = (random_bytes(32).unwrap(), random_bytes(32).unwrap());
    assert_ne!(a, b);
    // The end is filled too, and not only the start.
    let many = random_bytes(100_000).unwrap();
    assert!(many[99_900..].iter().any(|byte| *byte != 0));
}
