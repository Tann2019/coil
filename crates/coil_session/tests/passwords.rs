use coil_session::*;

const PASSWORD: &str = "correct horse";
/// Python's hashlib made it, from `PASSWORD` and the salt `0123456789abcdef`.
const KNOWN: &str = "pbkdf2-sha256$1000$MDEyMzQ1Njc4OWFiY2RlZg==$cBg8D2DungRB9k76szThf5ehfyBz991ay6PT8Srwk4M=";

fn quick(password: &str) -> String {
    hash_password_with_rounds(password, 10).unwrap()
}

#[test]
fn a_real_hash_has_600000_rounds() {
    assert_eq!(ROUNDS, 600_000);
    let hash = hash_password(PASSWORD).unwrap();
    assert!(hash.starts_with("pbkdf2-sha256$600000$"));
    assert!(check_password(PASSWORD, &hash));
    assert!(!check_password("correct horsf", &hash));
}

#[test]
fn a_hash_of_another_program_works() {
    assert!(check_password(PASSWORD, KNOWN));
    assert!(!check_password("wrong", KNOWN));
}

#[test]
fn each_hash_has_its_own_salt() {
    let (a, b) = (quick("same"), quick("same"));
    assert_ne!(a, b);
    assert!(check_password("same", &a) && check_password("same", &b));
}

#[test]
fn only_the_same_password_matches() {
    let hash = quick("Pässword 1");
    assert!(check_password("Pässword 1", &hash));
    for bad in ["", "pässword 1", "Pässword 1 ", " Pässword 1", "Pässword", "Pa\u{308}ssword 1", "\0Pässword 1"] {
        assert!(!check_password(bad, &hash), "{bad:?}");
    }
}

#[test]
fn passwords_have_a_limit() {
    assert!(hash_password_with_rounds("", 1).is_err());
    assert!(hash_password_with_rounds(&"x".repeat(1025), 1).is_err());
    assert!(hash_password_with_rounds(&"é".repeat(513), 1).is_err());
    let longest = "x".repeat(1024);
    let hash = quick(&longest);
    assert!(check_password(&longest, &hash));
    assert!(!check_password(&"x".repeat(1025), &hash));
    assert!(!check_password(&"x".repeat(1023), &hash));
}

#[test]
fn rounds_have_a_limit() {
    for rounds in [0, MAX_ROUNDS + 1, u32::MAX] {
        assert!(hash_password_with_rounds("x", rounds).is_err());
    }
}

#[test]
fn malformed_hashes_match_nothing() {
    let (salt, hash) = ("MDEyMzQ1Njc4OWFiY2RlZg==", KNOWN.rsplit_once('$').unwrap().1);
    let mut bad = vec![
        "$".to_string(),
        "$$$".to_string(),
        "$$$$$$$$".to_string(),
        PASSWORD.to_string(),
        "pbkdf2-sha256$1000$$".to_string(),
        format!("$2y$10${hash}"),
        format!("pbkdf2-sha1$1000${salt}${hash}"),
        format!("pbkdf2-sha256$1000${salt}$"),
        format!("pbkdf2-sha256$1000$${hash}"),
        format!("pbkdf2-sha256$1000$MDEy${hash}"),
        format!("pbkdf2-sha256$1000${salt}$MDEy"),
        format!("pbkdf2-sha256$1000$é${hash}"),
        format!("{KNOWN}$"),
        format!("{KNOWN} "),
        format!(" {KNOWN}"),
        format!("{KNOWN}{}", "=".repeat(1 << 20)),
    ];
    for rounds in ["", "0", "-1", "+1000", " 1000", "1e3", "5000001", "4294967295", "4294967296", "99999999999999999999999"] {
        bad.push(format!("pbkdf2-sha256${rounds}${salt}${hash}"));
    }
    for length in 0..KNOWN.len() {
        bad.push(KNOWN[..length].to_string());
    }
    for text in bad {
        assert!(!check_password(PASSWORD, &text), "{}", text.chars().take(120).collect::<String>());
        assert!(!check_password("", &text));
    }
}
