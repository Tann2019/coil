use coil_crypto::{base64, hmac_sha256};
use coil_session::{LIFETIME, MAX_COOKIE, Session};

const SECRET: &[u8] = b"0123456789abcdef0123456789abcdef";
const NOW: u64 = 1_800_000_000;

fn fresh() -> Session {
    Session::start(None, SECRET, NOW).unwrap()
}

/// The session of the next request.
fn next(session: &Session) -> Session {
    let next = Session::start(Some(&session.to_cookie(SECRET, NOW)), SECRET, NOW + 1).unwrap();
    assert_eq!(next.csrf_token(), session.csrf_token(), "the cookie was refused");
    next
}

/// Whether `start` takes a cookie as this session's.
fn is_taken(cookie: &str, session: &Session, now: u64) -> bool {
    Session::start(Some(cookie), SECRET, now).unwrap().csrf_token() == session.csrf_token()
}

fn cookie_base64(bytes: &[u8]) -> String {
    base64(bytes).replace('+', "-").replace('/', "_").replace('=', "")
}

/// Signs any text as a cookie, as only the server could.
fn signed(text: &str) -> String {
    let signature = hmac_sha256(SECRET, format!("coil session {text}").as_bytes());
    format!("{text}.{}", cookie_base64(&signature))
}

fn signed_payload(payload: &[u8]) -> String {
    signed(&format!("v1.{}.{}", NOW + 10, cookie_base64(payload)))
}

#[test]
fn a_new_session_is_empty_and_has_its_own_token() {
    let (a, b) = (fresh(), fresh());
    assert_eq!(a.csrf_token().len(), 64);
    assert_ne!(a.csrf_token(), b.csrf_token());
    assert_eq!(a.user_id(), None);
    assert_eq!(a.get("x"), None);
}

#[test]
fn values_and_the_user_come_back() {
    let mut session = fresh();
    session.put("name", "Zoë; \"x\"=\u{1F40D}\n\0%");
    session.put("", "empty key");
    session.put("empty", "");
    session.put("name2", "first");
    session.put("name2", "second");
    for id in [0, 1, -1, i64::MAX, i64::MIN, 0x0102_0304_0506_0708] {
        session.log_in(id).unwrap();
        assert_eq!(next(&session).user_id(), Some(id));
    }
    let session = next(&next(&session));
    assert_eq!(session.get("name"), Some("Zoë; \"x\"=\u{1F40D}\n\0%"));
    assert_eq!(session.get(""), Some("empty key"));
    assert_eq!(session.get("empty"), Some(""));
    assert_eq!(session.get("name2"), Some("second"));
    assert_eq!(session.get("other"), None);
}

#[test]
fn a_cookie_needs_no_escapes() {
    let mut session = fresh();
    session.put("bytes", &(0..500).filter_map(char::from_u32).collect::<String>());
    let cookie = session.to_cookie(SECRET, NOW);
    assert!(cookie.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte)));
}

#[test]
fn a_value_cannot_forge_another() {
    let mut plain = fresh();
    plain.put("a", "b");
    // The bytes of a whole other entry, and some separators of other formats.
    for trick in ["\u{1}\0\u{5}admin\0\u{1}1", "b\u{1}\0\u{5}admin\0\u{1}1", "&admin=1", ";admin=1", "\",\"admin\":\"1"] {
        let mut session = plain.clone();
        session.put("a", trick);
        session.put(trick, "c");
        let session = next(&session);
        assert_eq!(session.get("a"), Some(trick));
        assert_eq!(session.get(trick), Some("c"));
        assert_eq!(session.get("admin"), None);
        assert_eq!(session.user_id(), None);
    }
    // A value with the user's name isn't the user.
    plain.put("user_id", "1");
    assert_eq!(next(&plain).user_id(), None);
}

#[test]
fn two_splits_of_the_same_text_differ() {
    let (mut a, mut b) = (fresh(), fresh());
    a.put("ab", "c");
    b.put("a", "bc");
    assert_eq!(next(&a).get("a"), None);
    assert_eq!(next(&b).get("ab"), None);
}

#[test]
fn any_changed_character_gives_a_new_session() {
    let mut session = fresh();
    session.log_in(7).unwrap();
    let cookie = session.to_cookie(SECRET, NOW);
    assert!(is_taken(&cookie, &session, NOW));
    for i in 0..cookie.len() {
        for other in ["A", "B", "0", ".", "-", "", "é", "+", "="] {
            let changed = format!("{}{other}{}", &cookie[..i], &cookie[i + 1..]);
            if changed != cookie {
                let got = Session::start(Some(&changed), SECRET, NOW).unwrap();
                assert_ne!(got.csrf_token(), session.csrf_token(), "{changed}");
                assert_eq!(got.user_id(), None);
            }
        }
        assert!(!is_taken(&cookie[..i], &session, NOW));
    }
    for added in ["A", ".", "=", " "] {
        assert!(!is_taken(&format!("{cookie}{added}"), &session, NOW));
        assert!(!is_taken(&format!("{added}{cookie}"), &session, NOW));
    }
}

#[test]
fn another_secret_gives_a_new_session() {
    let session = fresh();
    let cookie = session.to_cookie(b"another secret, of the same size", NOW);
    assert!(!is_taken(&cookie, &session, NOW));
}

#[test]
fn garbage_gives_a_new_session() {
    let (dots, long) = (".".repeat(3000), "a".repeat(1 << 20));
    for bad in ["", ".", "..", "...", "....", "v1", "v1...", "v1.1.1.1", "\0", "é.é.é.é", &dots, &long] {
        assert_eq!(Session::start(Some(bad), SECRET, NOW).unwrap().user_id(), None);
    }
}

#[test]
fn signed_payloads_that_are_malformed_give_a_new_session() {
    let mut good = vec![7u8; 32];
    good.extend_from_slice(&[0, 1, 0, 1, b'k', 0, 1, b'v']);
    let get = |cookie: &str| Session::start(Some(cookie), SECRET, NOW).unwrap().get("k").map(String::from);
    // The test can sign, so the refusals below are the parser's.
    assert_eq!(get(&signed_payload(&good)).as_deref(), Some("v"));
    for length in 0..good.len() {
        assert_eq!(get(&signed_payload(&good[..length])), None);
    }
    for (index, byte) in [(32, 2), (33, 0), (33, 3), (34, 1), (35, 2), (35, 255), (37, 255), (38, 0), (38, 2), (39, 255)] {
        let mut bad = good.clone();
        bad[index] = byte;
        assert_eq!(get(&signed_payload(&bad)), None, "{index} {byte}");
    }
    let payload = cookie_base64(&good);
    for bad in [
        format!("v2.{}.{payload}", NOW + 10),
        format!("v1.{}.{payload}", NOW),
        format!("v1.-1.{payload}"),
        format!("v1..{payload}"),
        format!("v1.99999999999999999999999.{payload}"),
        format!("v1.{}.x.{payload}", NOW + 10),
        payload.clone(),
    ] {
        assert_eq!(get(&signed(&bad)), None, "{bad}");
    }
}

#[test]
fn a_cookie_expires_after_7_days() {
    assert_eq!(LIFETIME, 604_800);
    let session = fresh();
    let cookie = session.to_cookie(SECRET, NOW);
    assert!(is_taken(&cookie, &session, NOW + LIFETIME - 1));
    assert!(!is_taken(&cookie, &session, NOW + LIFETIME));
    assert!(!is_taken(&cookie, &session, u64::MAX));
    // A clock at the end of time doesn't overflow.
    assert!(!is_taken(&session.to_cookie(SECRET, u64::MAX), &session, u64::MAX));
}

#[test]
fn flash_lives_for_one_later_request() {
    let mut first = fresh();
    first.flash("notice", "old");
    first.flash("notice", "Saved.");
    assert_eq!(first.get("notice"), None);
    let second = next(&first);
    assert_eq!(second.get("notice"), Some("Saved."));
    let mut third = next(&second);
    assert_eq!(third.get("notice"), None);
    // It can be flashed again, and that is again for one request.
    third.flash("notice", "Again.");
    let fourth = next(&third);
    assert_eq!(fourth.get("notice"), Some("Again."));
    assert_eq!(next(&fourth).get("notice"), None);
}

#[test]
fn put_and_forget_replace_flash() {
    let mut first = fresh();
    first.put("a", "kept");
    first.flash("a", "flashed");
    first.flash("b", "flashed");
    let mut second = next(&first);
    assert_eq!(second.get("a"), Some("flashed"));
    assert_eq!(next(&second).get("a"), Some("kept"));
    second.put("a", "new");
    assert_eq!(second.get("a"), Some("new"));
    second.forget("b");
    assert_eq!(second.get("b"), None);
    second.flash("c", "x");
    second.forget("c");
    second.forget("a");
    let third = next(&second);
    assert_eq!((third.get("a"), third.get("c")), (None, None));
}

#[test]
fn logging_in_and_out_changes_the_token() {
    let mut session = fresh();
    session.put("basket", "3");
    let before = session.csrf_token().to_string();
    session.log_in(5).unwrap();
    let inside = session.csrf_token().to_string();
    assert_ne!(before, inside);
    assert!(!session.csrf_matches(&before));
    assert_eq!((session.user_id(), session.get("basket")), (Some(5), Some("3")));
    session.flash("x", "y");
    let mut session = next(&session);
    session.flash("z", "y");
    session.log_out().unwrap();
    assert_ne!(session.csrf_token(), inside);
    for session in [&session, &next(&session)] {
        assert_eq!(session.user_id(), None);
        for key in ["basket", "x", "z"] {
            assert_eq!(session.get(key), None);
        }
    }
}

#[test]
fn clear_also_logs_out() {
    let mut session = fresh();
    session.log_in(5).unwrap();
    session.put("a", "b");
    session.clear();
    assert_eq!((session.user_id(), session.get("a")), (None, None));
}

#[test]
fn csrf_matches_only_the_whole_token() {
    let (session, other) = (fresh(), fresh());
    let token = session.csrf_token();
    assert!(session.csrf_matches(token));
    let (longer, spaced, zeros) = (format!("{token}0"), format!(" {token}"), "0".repeat(64));
    for bad in ["", &token[1..], &token[..63], &longer, &spaced, &zeros, other.csrf_token()] {
        assert!(!session.csrf_matches(bad));
    }
}

#[test]
fn a_cookie_stays_under_its_limit() {
    let sizes = (0..50).chain(2880..2900).chain([100, 2000, 3000, 70_000]);
    for size in sizes {
        let mut session = fresh();
        session.log_in(i64::MAX).unwrap();
        session.put("big", &"x".repeat(size));
        // With the longest expiry.
        let cookie = session.to_cookie(SECRET, u64::MAX);
        assert!(cookie.len() <= MAX_COOKIE, "{size} gives {}", cookie.len());
        assert_eq!(next(&session).get("big").is_some(), session.fits(), "{size}");
        assert_eq!(session.fits(), size <= 2891, "{size}");
    }
}

#[test]
fn what_does_not_fit_is_left_out() {
    let mut session = fresh();
    session.log_in(9).unwrap();
    session.put("a", &"x".repeat(2000));
    session.put("huge", &"x".repeat(2000));
    session.put("small", "y");
    session.flash("notice", "z");
    assert!(!session.fits());
    let session = next(&session);
    assert_eq!(session.user_id(), Some(9));
    assert_eq!(session.get("a").map(str::len), Some(2000));
    assert_eq!(session.get("huge"), None);
    assert_eq!(session.get("small"), Some("y"));
    assert_eq!(session.get("notice"), Some("z"));
    assert!(session.fits());
}

#[test]
fn a_short_secret_signs_nothing() {
    for secret in [&b""[..], b"short", &[7; 31]] {
        assert!(Session::start(None, secret, NOW).is_err());
        assert_eq!(fresh().to_cookie(secret, NOW), "");
    }
}
