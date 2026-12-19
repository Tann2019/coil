//! Hex, and the base64 of RFC 4648 with its standard alphabet and its padding.

/// Lowercase.
pub fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        text.push(hex_digit(*byte >> 4));
        text.push(hex_digit(*byte & 15));
    }
    text
}

/// Takes either case. `None` if a digit is bad or there is an odd number of them.
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let (pairs, rest) = text.as_bytes().as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let mut bytes = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let [high, low] = *pair;
        bytes.push((hex_value(high)? << 4) | hex_value(low)?);
    }
    Some(bytes)
}

pub fn base64(bytes: &[u8]) -> String {
    let mut text = String::with_capacity((bytes.len() / 3).saturating_add(1).saturating_mul(4));
    let (groups, rest) = bytes.as_chunks::<3>();
    for group in groups {
        push_group(&mut text, *group, 4);
    }
    match rest {
        [a] => push_group(&mut text, [*a, 0, 0], 2),
        [a, b] => push_group(&mut text, [*a, *b, 0], 3),
        _ => {}
    }
    text
}

/// The exact inverse of `base64`. It refuses spaces, missing padding and unused bits that aren't 0, so each byte string
/// has a single encoding.
pub fn unbase64(text: &str) -> Option<Vec<u8>> {
    let (groups, rest) = text.as_bytes().as_chunks::<4>();
    if !rest.is_empty() {
        return None;
    }
    let mut bytes = Vec::with_capacity(groups.len().saturating_mul(3));
    let mut ended = false;
    for group in groups {
        if ended {
            return None;
        }
        let [a, b, c, d] = *group;
        let (first, second) = (base64_value(a)?, base64_value(b)?);
        bytes.push((first << 2) | (second >> 4));
        if c == b'=' {
            if d != b'=' || second & 15 != 0 {
                return None;
            }
            ended = true;
            continue;
        }
        let third = base64_value(c)?;
        bytes.push((second << 4) | (third >> 2));
        if d == b'=' {
            if third & 3 != 0 {
                return None;
            }
            ended = true;
            continue;
        }
        bytes.push((third << 6) | base64_value(d)?);
    }
    Some(bytes)
}

/// Pushes the first `digits` digits of a group, and pads it to 4.
fn push_group(text: &mut String, group: [u8; 3], digits: usize) {
    let [a, b, c] = group;
    let values = [a >> 2, ((a & 3) << 4) | (b >> 4), ((b & 15) << 2) | (c >> 6), c & 63];
    for i in 0..4 {
        text.push(if i < digits { base64_digit(values[i]) } else { '=' });
    }
}

/// `value` is under 16.
fn hex_digit(value: u8) -> char {
    let digit = if value < 10 { b'0'.wrapping_add(value) } else { b'a'.wrapping_add(value).wrapping_sub(10) };
    char::from(digit)
}

fn hex_value(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

/// `value` is under 64.
fn base64_digit(value: u8) -> char {
    let digit = match value {
        0..=25 => b'A' + value,
        26..=51 => b'a' + (value - 26),
        52..=61 => b'0' + (value - 52),
        62 => b'+',
        _ => b'/',
    };
    char::from(digit)
}

fn base64_value(digit: u8) -> Option<u8> {
    match digit {
        b'A'..=b'Z' => Some(digit - b'A'),
        b'a'..=b'z' => Some(digit - b'a' + 26),
        b'0'..=b'9' => Some(digit - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}
