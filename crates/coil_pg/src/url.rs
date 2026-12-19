use crate::error::DbError;
use std::time::Duration;

/// What a URL like `postgres://user:pass@host:port/name?connect_timeout=5&timeout=30` says. It has no `Debug`, since it
/// holds the password, and no error here quotes the URL.
pub(crate) struct Config {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: Option<String>,
    pub database: String,
    pub connect_timeout: Duration,
    /// For each read and write.
    pub timeout: Duration,
}

fn bad(message: &str) -> DbError {
    DbError::new("22023", &format!("bad database URL: {message}"))
}

pub(crate) fn parse(url: &str) -> Result<Config, DbError> {
    let rest = match url.split_once("://") {
        Some(("postgres" | "postgresql", rest)) => rest,
        _ => return Err(bad("it has to start with postgres://")),
    };
    let (rest, options) = rest.split_once('?').unwrap_or((rest, ""));
    let (server, name) = rest.split_once('/').unwrap_or((rest, ""));
    let Some((login, address)) = server.rsplit_once('@') else {
        return Err(bad("it has no user"));
    };
    let (user, password) = match login.split_once(':') {
        Some((user, password)) => (user, Some(decode(password)?)),
        None => (login, None),
    };
    let user = decode(user)?;
    if user.is_empty() {
        return Err(bad("it has no user"));
    }
    let (host, port) = parse_address(address)?;
    let database = if name.is_empty() { user.clone() } else { decode(name)? };
    let mut config = Config {
        host,
        port,
        user,
        password,
        database,
        connect_timeout: Duration::from_secs(5),
        timeout: Duration::from_secs(30),
    };
    for option in options.split('&') {
        if !option.is_empty() {
            set_option(&mut config, option)?;
        }
    }
    Ok(config)
}

fn parse_address(address: &str) -> Result<(String, u16), DbError> {
    let (host, port) = match address.strip_prefix('[') {
        Some(rest) => parse_bracketed(rest)?,
        None => address.split_once(':').unwrap_or((address, "5432")),
    };
    if host.is_empty() {
        return Err(bad("it has no host"));
    }
    match port.parse::<u16>() {
        Ok(port) if port > 0 => Ok((decode(host)?, port)),
        _ => Err(bad("the port is not a number")),
    }
}

/// An IPv6 address, after its `[`.
fn parse_bracketed(rest: &str) -> Result<(&str, &str), DbError> {
    let Some((host, after)) = rest.split_once(']') else {
        return Err(bad("the host has no ]"));
    };
    if after.is_empty() {
        return Ok((host, "5432"));
    }
    match after.strip_prefix(':') {
        Some(port) => Ok((host, port)),
        None => Err(bad("the port is not a number")),
    }
}

fn set_option(config: &mut Config, option: &str) -> Result<(), DbError> {
    let (name, value) = option.split_once('=').unwrap_or((option, ""));
    match name {
        "connect_timeout" => config.connect_timeout = parse_seconds(value)?,
        "timeout" => config.timeout = parse_seconds(value)?,
        "sslmode" => {
            // Never go on without encryption if the URL asks for it.
            if !matches!(value, "disable" | "allow" | "prefer") {
                return Err(DbError::new("0A000", "the database URL asks for TLS, which Coil does not support"));
            }
        }
        _ => return Err(bad("it has an unknown option")),
    }
    Ok(())
}

fn parse_seconds(text: &str) -> Result<Duration, DbError> {
    match text.parse::<u32>() {
        Ok(seconds) if seconds > 0 => Ok(Duration::from_secs(u64::from(seconds))),
        _ => Err(bad("a timeout is not a number of seconds")),
    }
}

/// Undoes `%20` and the like.
fn decode(text: &str) -> Result<String, DbError> {
    let mut bytes = Vec::new();
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let high = digit(rest.next());
        let low = digit(rest.next());
        match (high, low) {
            (Some(high), Some(low)) => bytes.push(high << 4 | low),
            _ => return Err(bad("a % is not followed by two hex digits")),
        }
    }
    // The protocol ends each name with a zero byte.
    if bytes.contains(&0) {
        return Err(bad("it has a zero byte"));
    }
    match String::from_utf8(bytes) {
        Ok(text) => Ok(text),
        Err(_) => Err(bad("it is not UTF-8")),
    }
}

fn digit(byte: Option<u8>) -> Option<u8> {
    match byte? {
        byte @ b'0'..=b'9' => Some(byte - b'0'),
        byte @ b'a'..=b'f' => Some(byte - b'a' + 10),
        byte @ b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
