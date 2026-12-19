//! The messages of the v3 protocol as bytes, with no IO. <https://www.postgresql.org/docs/17/protocol-message-formats.html>

use crate::error::DbError;
use crate::sql::Sql;
use crate::value::Value;

/// The most that a message's body may hold, in either direction.
pub(crate) const MAX_MESSAGE: usize = 64 * 1024 * 1024;

const PROTOCOL_3_0: i32 = 196_608;

#[derive(Debug, PartialEq)]
pub(crate) struct Column {
    pub name: String,
    pub type_id: u32,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Auth {
    Done,
    /// The mechanisms that the server offers.
    Sasl(Vec<String>),
    SaslContinue(String),
    SaslFinal(String),
    Unsupported(i32),
}

#[derive(Debug, PartialEq)]
pub(crate) enum Message {
    Auth(Auth),
    /// The transaction's status: `I` (none), `T` (open) or `E` (failed).
    Ready(u8),
    Columns(Vec<Column>),
    Row(Vec<Option<String>>),
    /// A statement has ended, and this is its tag, such as `UPDATE 3`.
    Complete(String),
    Error(DbError),
    /// The start of a COPY, which this client doesn't speak.
    Copy,
    /// A notice, a setting and the like.
    Other,
}

/// Reads a body from its start. Each method fails if the body is too short.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes, at: 0 }
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], DbError> {
        let Some(end) = self.at.checked_add(count) else {
            return Err(too_short());
        };
        let Some(part) = self.bytes.get(self.at..end) else {
            return Err(too_short());
        };
        self.at = end;
        Ok(part)
    }

    fn byte(&mut self) -> Result<u8, DbError> {
        match self.take(1)? {
            [byte] => Ok(*byte),
            _ => Err(too_short()),
        }
    }

    /// A count of two bytes, which can't be negative.
    fn count(&mut self) -> Result<usize, DbError> {
        let number = match self.take(2)? {
            [a, b] => i16::from_be_bytes([*a, *b]),
            _ => return Err(too_short()),
        };
        match usize::try_from(number) {
            Ok(count) => Ok(count),
            Err(_) => Err(DbError::protocol("a count is negative")),
        }
    }

    fn int32(&mut self) -> Result<i32, DbError> {
        match self.take(4)? {
            [a, b, c, d] => Ok(i32::from_be_bytes([*a, *b, *c, *d])),
            _ => Err(too_short()),
        }
    }

    fn uint32(&mut self) -> Result<u32, DbError> {
        match self.take(4)? {
            [a, b, c, d] => Ok(u32::from_be_bytes([*a, *b, *c, *d])),
            _ => Err(too_short()),
        }
    }

    /// Text that ends with a zero byte.
    fn text(&mut self) -> Result<String, DbError> {
        let start = self.at;
        while self.byte()? != 0 {}
        match self.bytes.get(start..self.at.saturating_sub(1)) {
            Some(bytes) => to_text(bytes),
            None => Err(too_short()),
        }
    }

    fn rest(&mut self) -> Result<String, DbError> {
        let count = self.bytes.len().saturating_sub(self.at);
        to_text(self.take(count)?)
    }

    fn end(&self) -> Result<(), DbError> {
        if self.at != self.bytes.len() {
            return Err(DbError::protocol("a message is longer than its contents"));
        }
        Ok(())
    }
}

fn too_short() -> DbError {
    DbError::protocol("a message is shorter than its contents")
}

fn to_text(bytes: &[u8]) -> Result<String, DbError> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Ok(String::from(text)),
        Err(_) => Err(DbError::protocol("the server sent text that is not UTF-8")),
    }
}

/// The kind of a message and the length of its body, from the five bytes before that.
pub(crate) fn parse_header(header: &[u8]) -> Result<(u8, usize), DbError> {
    let mut reader = Reader::new(header);
    let kind = reader.byte()?;
    // The length counts its own four bytes.
    let length = match usize::try_from(reader.int32()?) {
        Ok(length) => length.checked_sub(4),
        Err(_) => None,
    };
    match length {
        Some(length) if length <= MAX_MESSAGE => Ok((kind, length)),
        Some(_) => Err(DbError::new("54000", "the server sent a message of over 64 MiB")),
        None => Err(DbError::protocol("a message has a bad length")),
    }
}

pub(crate) fn parse_message(kind: u8, body: &[u8]) -> Result<Message, DbError> {
    let mut reader = Reader::new(body);
    match kind {
        b'R' => Ok(Message::Auth(parse_auth(&mut reader)?)),
        b'Z' => parse_ready(&mut reader),
        b'T' => parse_columns(&mut reader),
        b'D' => parse_row(&mut reader),
        b'C' => Ok(Message::Complete(reader.text()?)),
        // The answer to an empty statement.
        b'I' => Ok(Message::Complete(String::new())),
        b'E' => parse_error(&mut reader),
        b'G' | b'H' | b'W' => Ok(Message::Copy),
        // ParseComplete, BindComplete, NoData, ParameterStatus, BackendKeyData, NoticeResponse, NotificationResponse.
        b'1' | b'2' | b'n' | b'S' | b'K' | b'N' | b'A' => Ok(Message::Other),
        _ => Err(DbError::protocol("the server sent an unknown message")),
    }
}

fn parse_ready(reader: &mut Reader<'_>) -> Result<Message, DbError> {
    let status = reader.byte()?;
    reader.end()?;
    match status {
        b'I' | b'T' | b'E' => Ok(Message::Ready(status)),
        _ => Err(DbError::protocol("the server sent an unknown transaction status")),
    }
}

fn parse_auth(reader: &mut Reader<'_>) -> Result<Auth, DbError> {
    match reader.int32()? {
        0 => Ok(Auth::Done),
        10 => {
            let mut mechanisms = Vec::new();
            loop {
                let name = reader.text()?;
                if name.is_empty() {
                    return Ok(Auth::Sasl(mechanisms));
                }
                mechanisms.push(name);
            }
        }
        11 => Ok(Auth::SaslContinue(reader.rest()?)),
        12 => Ok(Auth::SaslFinal(reader.rest()?)),
        code => Ok(Auth::Unsupported(code)),
    }
}

fn parse_columns(reader: &mut Reader<'_>) -> Result<Message, DbError> {
    let count = reader.count()?;
    let mut columns = Vec::new();
    for _ in 0..count {
        let name = reader.text()?;
        reader.take(6)?; // The table, and the column's number in it.
        let type_id = reader.uint32()?;
        reader.take(6)?; // The type's size and modifier.
        if reader.count()? != 0 {
            return Err(DbError::protocol("a column is not in the text format"));
        }
        columns.push(Column { name, type_id });
    }
    reader.end()?;
    Ok(Message::Columns(columns))
}

fn parse_row(reader: &mut Reader<'_>) -> Result<Message, DbError> {
    let count = reader.count()?;
    let mut cells = Vec::new();
    for _ in 0..count {
        let length = reader.int32()?;
        if length == -1 {
            cells.push(None);
            continue;
        }
        let Ok(length) = usize::try_from(length) else {
            return Err(DbError::protocol("a value has a negative length"));
        };
        cells.push(Some(to_text(reader.take(length)?)?));
    }
    reader.end()?;
    Ok(Message::Row(cells))
}

/// An error is a list of fields, each a letter and its text.
fn parse_error(reader: &mut Reader<'_>) -> Result<Message, DbError> {
    let mut error = DbError::new("XX000", "the server gave no message");
    loop {
        let field = reader.byte()?;
        if field == 0 {
            return Ok(Message::Error(error));
        }
        let text = reader.text()?;
        match field {
            b'C' => error.code = text,
            b'M' => error.message = text,
            _ => {}
        }
    }
}

/// A value from its text and its type's fixed id in `pg_type`.
pub(crate) fn decode(type_id: u32, text: Option<String>) -> Result<Value, DbError> {
    let Some(text) = text else {
        return Ok(Value::Null);
    };
    match type_id {
        16 => match text.as_str() {
            "t" => Ok(Value::Bool(true)),
            "f" => Ok(Value::Bool(false)),
            _ => Err(DbError::protocol("a bool is neither t nor f")),
        },
        // int8, int2 and int4.
        20 | 21 | 23 => match text.parse::<i64>() {
            Ok(number) => Ok(Value::Int(number)),
            Err(_) => Err(DbError::protocol("an integer can't be read")),
        },
        _ => Ok(Value::Text(text)),
    }
}

/// The number of rows in a tag such as `INSERT 0 5`, or 0 if it has none.
pub(crate) fn affected_rows(tag: &str) -> u64 {
    match tag.rsplit_once(' ') {
        Some((_, count)) => count.parse::<u64>().unwrap_or(0),
        None => 0,
    }
}

fn too_large() -> DbError {
    DbError::new("54000", "a statement and its values are over 64 MiB")
}

fn put_text(body: &mut Vec<u8>, text: &str) -> Result<(), DbError> {
    if text.as_bytes().contains(&0) {
        return Err(DbError::new("22021", "a statement or a name has a zero byte"));
    }
    body.extend_from_slice(text.as_bytes());
    body.push(0);
    Ok(())
}

fn put_length(bytes: &mut Vec<u8>, length: usize) -> Result<(), DbError> {
    let Ok(length) = i32::try_from(length) else {
        return Err(too_large());
    };
    bytes.extend_from_slice(&length.to_be_bytes());
    Ok(())
}

/// Appends a message. `kind` is `None` only for the first one of a connection.
fn put_message(out: &mut Vec<u8>, kind: Option<u8>, body: &[u8]) -> Result<(), DbError> {
    if body.len() > MAX_MESSAGE {
        return Err(too_large());
    }
    if let Some(kind) = kind {
        out.push(kind);
    }
    put_length(out, body.len().saturating_add(4))?;
    out.extend_from_slice(body);
    Ok(())
}

pub(crate) fn startup(user: &str, database: &str) -> Result<Vec<u8>, DbError> {
    let mut body = Vec::new();
    body.extend_from_slice(&PROTOCOL_3_0.to_be_bytes());
    for (name, value) in [("user", user), ("database", database), ("client_encoding", "UTF8"), ("DateStyle", "ISO")] {
        put_text(&mut body, name)?;
        put_text(&mut body, value)?;
    }
    body.push(0);
    let mut out = Vec::new();
    put_message(&mut out, None, &body)?;
    Ok(out)
}

pub(crate) fn sasl_first(mechanism: &str, data: &str) -> Result<Vec<u8>, DbError> {
    let mut body = Vec::new();
    put_text(&mut body, mechanism)?;
    put_length(&mut body, data.len())?;
    body.extend_from_slice(data.as_bytes());
    let mut out = Vec::new();
    put_message(&mut out, Some(b'p'), &body)?;
    Ok(out)
}

pub(crate) fn sasl_next(data: &str) -> Result<Vec<u8>, DbError> {
    let mut out = Vec::new();
    put_message(&mut out, Some(b'p'), data.as_bytes())?;
    Ok(out)
}

/// Parse, Bind, Describe, Execute and Sync, for the unnamed statement and portal.
pub(crate) fn extended_query(sql: &Sql) -> Result<Vec<u8>, DbError> {
    let mut out = Vec::new();
    put_message(&mut out, Some(b'P'), &parse_body(sql.text())?)?;
    put_message(&mut out, Some(b'B'), &bind_body(sql.values())?)?;
    put_message(&mut out, Some(b'D'), b"P\0")?;
    put_message(&mut out, Some(b'E'), &[0, 0, 0, 0, 0])?; // With no limit on the rows.
    put_message(&mut out, Some(b'S'), &[])?;
    Ok(out)
}

fn parse_body(text: &str) -> Result<Vec<u8>, DbError> {
    let mut body = Vec::new();
    body.push(0); // The statement has no name.
    put_text(&mut body, text)?;
    body.extend_from_slice(&[0, 0]); // No types are given, so the server infers them.
    Ok(body)
}

fn bind_body(values: &[Value]) -> Result<Vec<u8>, DbError> {
    let Ok(count) = u16::try_from(values.len()) else {
        return Err(DbError::new("54000", "a statement has over 65535 values"));
    };
    let mut body = Vec::new();
    body.extend_from_slice(&[0, 0]); // The portal and the statement have no names.
    body.extend_from_slice(&[0, 0]); // Every value is in the text format.
    body.extend_from_slice(&count.to_be_bytes());
    for value in values {
        match value.to_text() {
            // Postgres refuses it too, but only after a round trip, and then a transaction would be lost.
            Some(text) if text.contains('\0') => return Err(DbError::new("22021", "a text holds a NUL, which Postgres can't store")),
            Some(text) => {
                put_length(&mut body, text.len())?;
                body.extend_from_slice(text.as_bytes());
            }
            None => body.extend_from_slice(&(-1i32).to_be_bytes()),
        }
    }
    body.extend_from_slice(&[0, 0]); // Every result is in the text format.
    Ok(body)
}

/// The simple protocol, where one text may hold several statements.
pub(crate) fn simple_query(script: &str) -> Result<Vec<u8>, DbError> {
    let mut body = Vec::new();
    put_text(&mut body, script)?;
    let mut out = Vec::new();
    put_message(&mut out, Some(b'Q'), &body)?;
    Ok(out)
}

pub(crate) const TERMINATE: [u8; 5] = [b'X', 0, 0, 0, 4];
