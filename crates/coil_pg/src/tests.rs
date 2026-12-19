//! Tests that need no database: bytes made by hand, and false servers on a local port.

use crate::protocol::{self, Auth, Column, MAX_MESSAGE, Message};
use crate::scram::Scram;
use crate::{Db, DbError, Pool, Sql, Value, url};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

// Messages from the server.

fn message(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut bytes = vec![kind];
    bytes.extend_from_slice(&(body.len() as i32 + 4).to_be_bytes());
    bytes.extend_from_slice(body);
    bytes
}

fn columns_body(columns: &[(&str, u32)]) -> Vec<u8> {
    let mut body = (columns.len() as i16).to_be_bytes().to_vec();
    for (name, type_id) in columns {
        body.extend_from_slice(name.as_bytes());
        body.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0]);
        body.extend_from_slice(&type_id.to_be_bytes());
        body.extend_from_slice(&[0, 8, 0xff, 0xff, 0xff, 0xff, 0, 0]);
    }
    body
}

fn row_body(cells: &[Option<&str>]) -> Vec<u8> {
    let mut body = (cells.len() as i16).to_be_bytes().to_vec();
    for cell in cells {
        match cell {
            Some(text) => {
                body.extend_from_slice(&(text.len() as i32).to_be_bytes());
                body.extend_from_slice(text.as_bytes());
            }
            None => body.extend_from_slice(&[0xff; 4]),
        }
    }
    body
}

const ERROR_BODY: &[u8] = b"SERROR\0VERROR\0C23505\0Mduplicate key\0Dwith a detail\0\0";

#[test]
fn reads_each_message() {
    let parse = |kind, body: &[u8]| protocol::parse_message(kind, body).unwrap();
    assert_eq!(parse(b'R', &[0, 0, 0, 0]), Message::Auth(Auth::Done));
    assert_eq!(parse(b'R', &[0, 0, 0, 5, 1, 2, 3, 4]), Message::Auth(Auth::Unsupported(5)));
    assert_eq!(
        parse(b'R', b"\0\0\0\x0aSCRAM-SHA-256-PLUS\0SCRAM-SHA-256\0\0"),
        Message::Auth(Auth::Sasl(vec!["SCRAM-SHA-256-PLUS".into(), "SCRAM-SHA-256".into()]))
    );
    assert_eq!(parse(b'R', b"\0\0\0\x0br=a,s=b"), Message::Auth(Auth::SaslContinue("r=a,s=b".into())));
    assert_eq!(parse(b'R', b"\0\0\0\x0cv=abc"), Message::Auth(Auth::SaslFinal("v=abc".into())));
    assert_eq!(parse(b'Z', b"T"), Message::Ready(b'T'));
    assert_eq!(
        parse(b'T', &columns_body(&[("id", 20), ("name", 25)])),
        Message::Columns(vec![Column { name: "id".into(), type_id: 20 }, Column { name: "name".into(), type_id: 25 }])
    );
    assert_eq!(
        parse(b'D', &row_body(&[Some("7"), None, Some("")])),
        Message::Row(vec![Some("7".into()), None, Some("".into())])
    );
    assert_eq!(parse(b'C', b"UPDATE 3\0"), Message::Complete("UPDATE 3".into()));
    assert_eq!(parse(b'E', ERROR_BODY), Message::Error(DbError::new("23505", "duplicate key")));
    assert_eq!(parse(b'E', b"\0"), Message::Error(DbError::new("XX000", "the server gave no message")));
    assert_eq!(parse(b'G', b""), Message::Copy);
    assert_eq!(parse(b'S', b"TimeZone\0UTC\0"), Message::Other);
}

#[test]
fn refuses_every_truncated_message() {
    let whole: Vec<(u8, Vec<u8>)> = vec![
        (b'R', b"\0\0\0\x0aSCRAM-SHA-256\0\0".to_vec()),
        (b'Z', b"I".to_vec()),
        (b'T', columns_body(&[("id", 20), ("name", 25)])),
        (b'D', row_body(&[Some("7"), None, Some("text")])),
        (b'C', b"UPDATE 3\0".to_vec()),
        (b'E', ERROR_BODY.to_vec()),
    ];
    for (kind, body) in whole {
        assert!(protocol::parse_message(kind, &body).is_ok());
        for length in 0..body.len() {
            let error = protocol::parse_message(kind, &body[..length]).unwrap_err();
            assert_eq!(error.code, "08P01", "{} cut to {length}", kind as char);
        }
    }
}

#[test]
fn refuses_hostile_messages() {
    let refuse = |kind, body: &[u8]| assert_eq!(protocol::parse_message(kind, body).unwrap_err().code, "08P01", "{body:?}");
    refuse(b'D', &[0xff, 0xff]); // -1 values
    refuse(b'D', &[0x7f, 0xff]); // 32767 values, and none there
    refuse(b'D', &[0, 1, 0xff, 0xff, 0xff, 0xfe]); // a value of length -2
    refuse(b'D', &[0, 1, 0x7f, 0xff, 0xff, 0xff, b'a']); // a value of 2 GiB
    refuse(b'D', &[0, 1, 0x80, 0, 0, 0]); // the least length
    refuse(b'D', &[0, 1, 0, 0, 0, 1, 0xff]); // not UTF-8
    refuse(b'D', &[0, 0, 9]); // a byte too many
    refuse(b'T', &[0x80, 0]);
    refuse(b'T', b"\0\x01name with no end");
    refuse(b'Z', b"X");
    refuse(b'Z', b"II");
    refuse(b'C', b"no end");
    refuse(b'E', b"Mno end");
    refuse(b'?', b"");
    let mut binary = columns_body(&[("id", 20)]);
    *binary.last_mut().unwrap() = 1;
    refuse(b'T', &binary);
}

#[test]
fn reads_headers_with_care() {
    assert_eq!(protocol::parse_header(&[b'Z', 0, 0, 0, 5]).unwrap(), (b'Z', 1));
    assert_eq!(protocol::parse_header(&[b'Z', 0, 0, 0, 4]).unwrap(), (b'Z', 0));
    for length in [0i32, 1, 3, -1, i32::MIN] {
        let mut header = vec![b'Z'];
        header.extend_from_slice(&length.to_be_bytes());
        assert_eq!(protocol::parse_header(&header).unwrap_err().code, "08P01");
    }
    let mut header = vec![b'D'];
    header.extend_from_slice(&(MAX_MESSAGE as i32 + 4).to_be_bytes());
    assert_eq!(protocol::parse_header(&header).unwrap().1, MAX_MESSAGE);
    for length in [MAX_MESSAGE as i32 + 5, i32::MAX] {
        let mut header = vec![b'D'];
        header.extend_from_slice(&length.to_be_bytes());
        assert_eq!(protocol::parse_header(&header).unwrap_err().code, "54000");
    }
    for length in 0..5 {
        assert!(protocol::parse_header(&[b'Z', 0, 0, 0, 5][..length]).is_err());
    }
}

/// No bytes make the parser panic, which is an abort in Rattle.
#[test]
fn survives_random_bytes() {
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let seeds = [columns_body(&[("id", 20), ("b", 16)]), row_body(&[Some("7"), None]), ERROR_BODY.to_vec(), vec![0; 12]];
    for _ in 0..200_000 {
        let mut body = seeds[random() as usize % seeds.len()].clone();
        for _ in 0..random() % 4 {
            let at = random() as usize % body.len();
            body[at] = random() as u8;
        }
        body.truncate(random() as usize % (body.len() + 1));
        for kind in *b"RZTDCEIS" {
            let _ = protocol::parse_message(kind, &body);
        }
    }
}

#[test]
fn decodes_values_by_type() {
    let decode = |type_id, text: &str| protocol::decode(type_id, Some(text.into()));
    assert_eq!(decode(16, "t").unwrap(), Value::Bool(true));
    assert_eq!(decode(16, "f").unwrap(), Value::Bool(false));
    assert_eq!(decode(21, "-32768").unwrap(), Value::Int(-32768));
    assert_eq!(decode(23, "5").unwrap(), Value::Int(5));
    assert_eq!(decode(20, "-9223372036854775808").unwrap(), Value::Int(i64::MIN));
    assert_eq!(decode(1700, "1.50").unwrap(), Value::Text("1.50".into()));
    assert_eq!(protocol::decode(20, None).unwrap(), Value::Null);
    assert_eq!(decode(16, "yes").unwrap_err().code, "08P01");
    assert_eq!(decode(20, "9223372036854775808").unwrap_err().code, "08P01");
    assert_eq!(decode(20, "").unwrap_err().code, "08P01");
}

#[test]
fn reads_tags() {
    for (tag, rows) in [("INSERT 0 5", 5), ("UPDATE 3", 3), ("SELECT 2", 2), ("CREATE TABLE", 0), ("", 0), ("X -1", 0)] {
        assert_eq!(protocol::affected_rows(tag), rows, "{tag}");
    }
}

// Messages to the server.

#[test]
fn writes_the_startup() {
    let bytes = protocol::startup("ann", "blog").unwrap();
    let mut wanted = vec![0, 0, 0, bytes.len() as u8, 0, 3, 0, 0];
    wanted.extend_from_slice(b"user\0ann\0database\0blog\0client_encoding\0UTF8\0DateStyle\0ISO\0\0");
    assert_eq!(bytes, wanted);
    assert_eq!(protocol::startup("a\0database\0secret", "blog").unwrap_err().code, "22021");
}

#[test]
fn writes_an_extended_query() {
    let mut sql = Sql::new("select ");
    sql.bind("a'b".into());
    sql.push(", ");
    sql.bind(Value::Null);
    sql.push(", ");
    sql.bind(Value::Int(-7));
    sql.push(", ");
    sql.bind(true.into());
    let mut wanted = message(b'P', b"\0select $1, $2, $3, $4\0\0\0");
    wanted.extend(message(
        b'B',
        b"\0\0\0\0\0\x04\0\0\0\x03a'b\xff\xff\xff\xff\0\0\0\x02-7\0\0\0\x04true\0\0",
    ));
    wanted.extend(message(b'D', b"P\0"));
    wanted.extend(message(b'E', b"\0\0\0\0\0"));
    wanted.extend(message(b'S', b""));
    assert_eq!(protocol::extended_query(&sql).unwrap(), wanted);
}

#[test]
fn writes_the_other_messages() {
    assert_eq!(protocol::simple_query("select 1").unwrap(), message(b'Q', b"select 1\0"));
    assert_eq!(protocol::simple_query("select 1\0; x").unwrap_err().code, "22021");
    assert_eq!(protocol::sasl_first("M", "n,,").unwrap(), message(b'p', b"M\0\0\0\0\x03n,,"));
    assert_eq!(protocol::sasl_next("c=biws").unwrap(), message(b'p', b"c=biws"));
    assert_eq!(protocol::TERMINATE.to_vec(), message(b'X', b""));
}

#[test]
fn refuses_to_send_too_much() {
    let mut many = Sql::new("select ");
    for _ in 0..65536 {
        many.bind(Value::Null);
    }
    assert_eq!(protocol::extended_query(&many).unwrap_err().code, "54000");
    let mut large = Sql::new("select ");
    large.bind(Value::Text("x".repeat(MAX_MESSAGE)));
    assert_eq!(protocol::extended_query(&large).unwrap_err().code, "54000");
}

#[test]
fn keeps_values_out_of_the_text() {
    let hostile = "1; drop table users; --";
    let mut sql = Sql::new("select * from t where a = ");
    sql.bind(hostile.into());
    sql.push(" limit");
    sql.bind(5.into());
    sql.push("0");
    sql.push("");
    sql.push("1");
    assert_eq!(sql.text(), "select * from t where a = $1 limit $2 01");
    assert_eq!(sql.values(), [Value::Text(hostile.into()), Value::Int(5)]);
}

#[test]
fn converts_values() {
    assert_eq!(Value::from(Some("a")), Value::Text("a".into()));
    assert_eq!(Value::from(None::<i64>), Value::Null);
    assert_eq!(Value::from(3), Value::Int(3));
    assert_eq!(Value::from(String::from("b")), Value::Text("b".into()));
}

// URLs.

#[test]
fn reads_urls() {
    let config = url::parse("postgres://an%40n:p%3Aa:s%2Fs@db.local:6000/my%20blog?sslmode=disable&timeout=7").unwrap();
    assert_eq!(config.host, "db.local");
    assert_eq!(config.port, 6000);
    assert_eq!(config.user, "an@n");
    assert_eq!(config.password.as_deref(), Some("p:a:s/s"));
    assert_eq!(config.database, "my blog");
    assert_eq!(config.timeout, Duration::from_secs(7));

    let config = url::parse("postgresql://ann@[::1]").unwrap();
    assert_eq!((config.host.as_str(), config.port), ("::1", 5432));
    assert_eq!((config.password, config.database.as_str()), (None, "ann"));
}

#[test]
fn refuses_bad_urls_without_quoting_them() {
    for text in [
        "", "mysql://a:secret@h/d", "postgres://h/d", "postgres://:secret@h/d", "postgres://a:secret@/d",
        "postgres://a:secret@h:0/d", "postgres://a:secret@h:70000/d", "postgres://a:secret@h:x/d",
        "postgres://a:secret%@h/d", "postgres://a:secret%zz@h/d", "postgres://a:secret%00@h/d",
        "postgres://a:secret%ff@h/d", "postgres://a:secret@[::1/d", "postgres://a:secret@[::1]5/d",
        "postgres://a:secret@h/d?timeout=0", "postgres://a:secret@h/d?timeout=secret", "postgres://a:secret@h/d?secret=1",
    ] {
        let error = url::parse(text).err().unwrap();
        assert_eq!(error.code, "22023", "{text}");
        assert!(!error.message.contains("secret"), "{text}");
    }
    assert_eq!(url::parse("postgres://a@h/d?sslmode=require").err().unwrap().code, "0A000");
}

// SCRAM.

const RFC_NONCE: &str = "rOprNGfwEbeRWgbNEkqO";
const RFC_CHALLENGE: &str = "r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096";

/// The example of RFC 7677.
#[test]
fn answers_the_rfc_example() {
    let mut scram = Scram::new("user", "pencil", RFC_NONCE);
    assert_eq!(scram.first_message(), "n,,n=user,r=rOprNGfwEbeRWgbNEkqO");
    assert_eq!(
        scram.answer(RFC_CHALLENGE).unwrap(),
        "c=biws,r=rOprNGfwEbeRWgbNEkqO%hvYDpWUa2RaTCAfuxFIlj)hNlF$k0,p=dHzbZapWIk4jUhN+Ute9ytag9zjfMHgsqmmiz7AndVQ="
    );
    assert!(!scram.is_done());
    scram.check("v=6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4=").unwrap();
    assert!(scram.is_done());
}

#[test]
fn refuses_a_false_scram_server() {
    for challenge in [
        "", "r=", "e=other-error", "s=W22Z,r=x,i=4096", "m=ext,r=rOprNGfwEbeRWgbNEkqOx,s=W22Z,i=4096",
        "r=other,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096", // another nonce
        "r=rOprNGfwEbeRWgbNEkqO,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096", // only ours
        "r=rOprNGfwEbeRWgbNEkqOx,s=*,i=4096",
        "r=rOprNGfwEbeRWgbNEkqOx,s=W22Z,i=1", "r=rOprNGfwEbeRWgbNEkqOx,s=W22Z,i=4095",
        "r=rOprNGfwEbeRWgbNEkqOx,s=W22Z,i=4294967295", "r=rOprNGfwEbeRWgbNEkqOx,s=W22Z,i=-1",
        "r=rOprNGfwEbeRWgbNEkqOx,s=W22Z",
    ] {
        let error = Scram::new("user", "pencil", RFC_NONCE).answer(challenge).unwrap_err();
        assert_eq!(error.code, "28000", "{challenge}");
    }
    let mut scram = Scram::new("user", "pencil", RFC_NONCE);
    assert!(scram.check("v=6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4=").is_err(), "before any proof");
    scram.answer(RFC_CHALLENGE).unwrap();
    for last in ["", "v=", "v=*", "v=6rri", "v=7rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4=", "e=invalid-proof"] {
        assert_eq!(scram.check(last).unwrap_err().code, "28000", "{last}");
        assert!(!scram.is_done());
    }
    assert!(scram.answer(RFC_CHALLENGE).is_err(), "a second challenge");
}

// Whole connections, to false servers.

fn read_some(stream: &mut TcpStream) -> Vec<u8> {
    let mut buffer = vec![0; 65536];
    let count = stream.read(&mut buffer).unwrap_or(0);
    buffer.truncate(count);
    buffer
}

/// Runs a server for one client, and gives its URL.
fn serve<F: FnOnce(TcpStream) + Send + 'static>(work: F) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || work(listener.accept().unwrap().0));
    format!("postgres://ann:pencil@127.0.0.1:{port}/blog?connect_timeout=1&timeout=1")
}

/// A server that answers each request with the next of these. After the last it closes, or waits for the client to.
fn replay(replies: Vec<Vec<u8>>, closes: bool) -> String {
    serve(move |mut stream| {
        for reply in replies {
            read_some(&mut stream);
            let _ = stream.write_all(&reply);
        }
        while !closes && !read_some(&mut stream).is_empty() {}
    })
}

fn welcome() -> Vec<u8> {
    let mut bytes = message(b'R', &[0, 0, 0, 0]);
    bytes.extend(message(b'S', b"server_version\x0017.2\0"));
    bytes.extend(message(b'K', &[0, 0, 0, 1, 0, 0, 0, 2]));
    bytes.extend(message(b'Z', b"I"));
    bytes
}

/// What one query gets from a server that sends this for it.
fn query_against(reply: Vec<u8>, closes: bool) -> (Db, Result<Vec<crate::Row>, DbError>) {
    let mut db = Db::connect(&replay(vec![welcome(), reply], closes)).unwrap();
    let result = db.query(&Sql::new("select 1"));
    (db, result)
}

fn join(messages: &[Vec<u8>]) -> Vec<u8> {
    messages.concat()
}

#[test]
fn runs_a_query_against_a_replay() {
    let (db, rows) = query_against(
        join(&[
            message(b'1', b""),
            message(b'2', b""),
            message(b'T', &columns_body(&[("id", 23), ("id", 25), ("ok", 16)])),
            message(b'D', &row_body(&[Some("7"), Some("later"), Some("t")])),
            message(b'N', b"SNOTICE\0\0"),
            message(b'C', b"SELECT 1\0"),
            message(b'Z', b"I"),
        ]),
        false,
    );
    let rows = rows.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].int("id"), Ok(7), "the first of two columns with one name");
    assert_eq!(rows[0].bool("ok"), Ok(true));
    assert_eq!(rows[0].int("ok").unwrap_err().code, "42804");
    assert_eq!(rows[0].text("no").unwrap_err().code, "42703");
    assert!(!db.is_closed());
}

#[test]
fn closes_after_a_breach_of_the_protocol() {
    let columns = message(b'T', &columns_body(&[("id", 23)]));
    for (reply, code) in [
        (message(b'?', b""), "08P01"),
        (b"HTTP/1.1 400 Bad Request\r\n\r\n".to_vec(), "54000"), // "TTP/" as a length is over the limit
        (vec![b'D', 0x7f, 0xff, 0xff, 0xff], "54000"),
        (vec![b'D', 0, 0, 0, 3], "08P01"),
        (message(b'D', &row_body(&[Some("1")])), "08P01"), // a row before its columns
        (join(&[columns.clone(), message(b'D', &row_body(&[]))]), "08P01"),
        (join(&[columns.clone(), message(b'D', &row_body(&[Some("x")]))]), "08P01"),
        (message(b'Z', b"I"), "08P01"), // ready with no answer
        (message(b'R', &[0, 0, 0, 0]), "08P01"),
        (message(b'G', &[0, 0, 0]), "0A000"),
        (message(b'H', &[0, 0, 0]), "0A000"),
    ] {
        let (mut db, result) = query_against(reply.clone(), false);
        assert_eq!(result.unwrap_err().code, code, "{reply:?}");
        assert!(db.is_closed());
        assert_eq!(db.query(&Sql::new("select 1")).unwrap_err().code, "08003");
    }
}

#[test]
fn notices_a_lost_or_silent_server() {
    let cut = message(b'D', &row_body(&[Some("a longer value")]))[..12].to_vec();
    let (db, result) = query_against(cut.clone(), true);
    assert_eq!(result.unwrap_err().code, "08006");
    assert!(db.is_closed());

    let start = Instant::now();
    let (db, result) = query_against(cut, false);
    let error = result.unwrap_err();
    assert_eq!((error.code.as_str(), error.message.as_str()), ("08006", "the database did not answer in time"));
    assert!(db.is_closed());
    assert!(start.elapsed() < Duration::from_secs(5));

    let fatal = message(b'E', b"SFATAL\0C57P01\0Mterminating connection\0\0");
    let (db, result) = query_against(fatal, true);
    assert_eq!(result.unwrap_err().code, "57P01", "the server's reason, and not the closed connection");
    assert!(db.is_closed());
}

#[test]
fn limits_how_much_a_result_holds() {
    let url = serve(|mut stream| {
        read_some(&mut stream);
        stream.write_all(&welcome()).unwrap();
        read_some(&mut stream);
        stream.write_all(&message(b'T', &columns_body(&[("t", 25)]))).unwrap();
        let row = message(b'D', &row_body(&[Some(&"x".repeat(8 * 1024 * 1024))]));
        while stream.write_all(&row).is_ok() {}
    });
    let mut db = Db::connect(&url).unwrap();
    db.set_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(db.query(&Sql::new("select t")).unwrap_err().code, "54000");
    assert!(db.is_closed());
}

#[test]
fn refuses_old_and_odd_authentication() {
    for (request, word) in [
        (vec![0, 0, 0, 3], "cleartext"),
        (vec![0, 0, 0, 5, 1, 2, 3, 4], "MD5"),
        (vec![0, 0, 0, 7], "unknown"),
    ] {
        let error = Db::connect(&replay(vec![message(b'R', &request)], false)).unwrap_err();
        assert_eq!(error.code, "28000");
        assert!(error.message.contains(word) && error.message.contains("scram-sha-256"), "{}", error.message);
    }
    for (reply, code) in [
        (message(b'R', b"\0\0\0\x0aSCRAM-SHA-1\0\0"), "28000"),
        (message(b'R', b"\0\0\0\x0br=a,s=b,i=4096"), "08P01"), // the middle of SCRAM first
        (message(b'Z', b"I"), "08P01"),                        // ready with no authentication
        (message(b'E', b"C3D000\0Mno such database\0\0"), "3D000"),
        (join(&vec![message(b'N', b"\0"); 1001]), "08P01"), // notices with no end
        (join(&[message(b'R', &[0, 0, 0, 0]), message(b'R', &[0, 0, 0, 0])]), "08P01"),
    ] {
        assert_eq!(Db::connect(&replay(vec![reply], false)).unwrap_err().code, code);
    }
    let url = replay(vec![message(b'R', b"\0\0\0\x0aSCRAM-SHA-256\0\0")], false).replace(":pencil@", "@");
    assert!(Db::connect(&url).unwrap_err().message.contains("has none"));
}

/// A server that doesn't know the password can't pretend that it does.
#[test]
fn refuses_a_server_that_does_not_prove_itself() {
    let false_final = message(b'R', b"\0\0\0\x0cv=6rriTRBi23WpRR/wtup+mMhUZUn/dB5nLTJRsjl95G4=");
    for last in [false_final, Vec::new()] {
        let url = serve(move |mut stream| {
            read_some(&mut stream);
            stream.write_all(&message(b'R', b"\0\0\0\x0aSCRAM-SHA-256\0\0")).unwrap();
            let first = String::from_utf8_lossy(&read_some(&mut stream)).into_owned();
            let nonce = first.rsplit_once("r=").unwrap().1;
            let challenge = format!("\0\0\0\x0br={nonce}more,s=W22ZaJ0SNY7soEsUEjb6gQ==,i=4096");
            stream.write_all(&message(b'R', challenge.as_bytes())).unwrap();
            read_some(&mut stream);
            let _ = stream.write_all(&join(&[last, welcome()]));
            read_some(&mut stream);
        });
        assert_eq!(Db::connect(&url).unwrap_err().code, "28000");
    }
}

#[test]
fn says_why_it_can_not_connect() {
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let pool = Pool::new(&format!("postgres://ann:pencil@127.0.0.1:{port}/blog"), 1);
    for _ in 0..3 {
        // A failed try gives its place back, or the second would wait in vain.
        let error = pool.get().unwrap_err();
        assert_eq!(error.code, "08001");
        assert!(!error.message.contains("pencil"));
    }
}

#[test]
fn a_trickle_of_notices_does_not_stretch_the_timeout() {
    let trickle = |mut stream: TcpStream, bytes: Vec<u8>| {
        while stream.write_all(&bytes).is_ok() {
            thread::sleep(Duration::from_millis(200));
        }
    };
    let query = serve(move |mut stream| {
        read_some(&mut stream);
        stream.write_all(&welcome()).unwrap();
        read_some(&mut stream);
        trickle(stream, message(b'N', b"SNOTICE\0\0"));
    });
    let mut db = Db::connect(&query).unwrap();
    let started = Instant::now();
    assert!(db.query(&Sql::new("select 1")).is_err() && db.is_closed());
    assert!(started.elapsed() < Duration::from_secs(3));

    let start = serve(move |mut stream| {
        read_some(&mut stream);
        stream.write_all(&message(b'R', &[0, 0, 0, 0])).unwrap();
        trickle(stream, message(b'S', b"a\0b\0"));
    });
    let started = Instant::now();
    assert!(Db::connect(&start).is_err());
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn refuses_a_nul_before_sending_anything() {
    let mut sql = Sql::new("select ");
    sql.bind(Value::Text(String::from("a\0b")));
    assert_eq!(protocol::extended_query(&sql).unwrap_err().code, "22021");
}
