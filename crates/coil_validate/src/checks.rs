//! The checks of a value's shape, and the words of the messages.

/// Whether the form may never be filled in again with this field.
pub(crate) fn is_secret(field: &str) -> bool {
    let name = field.to_ascii_lowercase();
    name.contains("password") || name.contains("_token")
}

/// `post_title` is "post title".
pub(crate) fn words(field: &str) -> String {
    let mut text = String::new();
    for letter in field.chars() {
        text.push(if letter == '_' || letter == '-' || letter == '.' { ' ' } else { letter });
    }
    text
}

pub(crate) fn characters(count: usize) -> String {
    if count == 1 { String::from("1 character") } else { format!("{count} characters") }
}

/// A text's length in characters. A line break is one, as it is for a `textarea`'s `maxlength`, though a browser sends two.
pub(crate) fn length(text: &str) -> usize {
    let mut count = 0usize;
    let mut last = ' ';
    for letter in text.chars() {
        if letter != '\n' || last != '\r' {
            count = count.saturating_add(1);
        }
        last = letter;
    }
    count
}

/// Whether a value looks like `name@example.com`. It takes only ASCII, and a domain with a dot. Only a message to the
/// address can show that it works.
pub(crate) fn is_email(text: &str) -> bool {
    if text.len() > 254 {
        return false;
    }
    let Some((name, domain)) = text.split_once('@') else {
        return false;
    };
    is_email_name(name) && is_domain(domain)
}

fn is_email_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 64 {
        return false;
    }
    for part in name.split('.') {
        if part.is_empty() {
            return false;
        }
        for byte in part.bytes() {
            if !is_email_byte(byte) {
                return false;
            }
        }
    }
    true
}

fn is_email_byte(byte: u8) -> bool {
    match byte {
        b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'/' | b'=' | b'?' | b'^' | b'_' | b'`' => true,
        b'{' | b'|' | b'}' | b'~' => true,
        _ => byte.is_ascii_alphanumeric(),
    }
}

fn is_domain(domain: &str) -> bool {
    let mut labels = 0usize;
    for label in domain.split('.') {
        if label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-') {
            return false;
        }
        for byte in label.bytes() {
            if byte != b'-' && !byte.is_ascii_alphanumeric() {
                return false;
            }
        }
        labels = labels.saturating_add(1);
    }
    labels >= 2
}

/// Whether a value is digits, with a `-` or nothing before them, and fits in an `i64`.
pub(crate) fn is_integer(text: &str) -> bool {
    !text.starts_with('+') && text.parse::<i64>().is_ok()
}
