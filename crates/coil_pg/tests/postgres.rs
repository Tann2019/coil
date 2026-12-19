//! Tests against a real Postgres, at COIL_TEST_DATABASE_URL. `with_postgres.sh` starts one. Without it they do nothing.

use coil_pg::{Db, Pool, Sql, Value};
use std::thread;
use std::time::{Duration, Instant};

fn url() -> Option<String> {
    let url = std::env::var("COIL_TEST_DATABASE_URL").ok();
    if url.is_none() {
        eprintln!("skipped, since COIL_TEST_DATABASE_URL is not set");
    }
    url
}

fn connect() -> Option<Db> {
    Some(Db::connect(&url()?).unwrap())
}

/// The one value of a statement with a value between two pieces.
fn select(db: &mut Db, before: &'static str, value: Value, after: &'static str) -> Value {
    let mut sql = Sql::new(before);
    sql.bind(value);
    sql.push(after);
    sql.push(" as it");
    db.query(&sql).unwrap()[0].value("it").unwrap().clone()
}

const HOSTILE: [&str; 14] = [
    "'; drop table notes; --",
    "\"; drop table notes; --",
    "' or '1'='1",
    "\\'; drop table notes; --",
    "$1",
    "$$; drop table notes; $$",
    "/* */ -- ;",
    "%_\\%",
    "",
    " ",
    "NULL",
    "line\r\nbreak\ttab\x01\x7f",
    "ünïcode 漢字 🦀 \u{202e}\u{feff}",
    "{\"a\": \"'\"}",
];

#[test]
fn hostile_text_round_trips_as_data() {
    let Some(mut db) = connect() else { return };
    db.execute(&Sql::new("create temp table notes (id int8 generated always as identity, body text not null)")).unwrap();
    for text in HOSTILE {
        let mut insert = Sql::new("insert into notes (body) values (");
        insert.bind(text.into());
        insert.push(") returning id, body");
        let rows = db.query(&insert).unwrap();
        assert_eq!(rows[0].text("body").unwrap(), text);

        let mut find = Sql::new("select id from notes where body = ");
        find.bind(text.into());
        let found = db.query(&find).unwrap();
        assert_eq!(found.len(), 1, "{text:?} matches only itself");
        assert_eq!(found[0].int("id"), rows[0].int("id"));
    }
    let count = db.query(&Sql::new("select count(*) as n from notes")).unwrap()[0].int("n").unwrap();
    assert_eq!(count, HOSTILE.len() as i64);

    // A number's place takes no text, and text with a zero byte can't be stored.
    let mut sql = Sql::new("select body from notes where id = ");
    sql.bind("1 or true".into());
    assert_eq!(db.query(&sql).unwrap_err().code, "22P02");
    let mut sql = Sql::new("insert into notes (body) values (");
    sql.bind("a\0b".into());
    sql.push(")");
    assert_eq!(db.execute(&sql).unwrap_err().code, "22021");
    assert!(!db.is_closed());
}

#[test]
fn decodes_each_type() {
    let Some(mut db) = connect() else { return };
    let row = &db
        .query(&Sql::new(
            "select true as yes, false as no, (-32768)::int2 as small, 2147483647 as middle,
                    '-9223372036854775808'::int8 as big, 'a'::text as t, 'b'::varchar(3) as v, 'c'::char(3) as c,
                    null::int as nothing, 12.50::numeric as n, '2026-12-19 08:09:10'::timestamp as at,
                    '2026-12-19'::date as day, 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'::uuid as u,
                    '{\"a\": [1]}'::jsonb as j, '{1,2}'::int[] as list, 1.5::float8 as f",
        ))
        .unwrap()[0];
    assert_eq!(row.bool("yes"), Ok(true));
    assert_eq!(row.bool("no"), Ok(false));
    assert_eq!(row.int("small"), Ok(-32768));
    assert_eq!(row.int("middle"), Ok(2147483647));
    assert_eq!(row.int("big"), Ok(i64::MIN));
    assert_eq!(row.value("nothing"), Some(&Value::Null));
    assert_eq!(row.int("nothing").unwrap_err().code, "22002");
    for (column, text) in [
        ("t", "a"),
        ("v", "b"),
        ("c", "c  "),
        ("n", "12.50"),
        ("at", "2026-12-19 08:09:10"),
        ("day", "2026-12-19"),
        ("u", "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
        ("j", "{\"a\": [1]}"),
        ("list", "{1,2}"),
        ("f", "1.5"),
    ] {
        assert_eq!(row.text(column).unwrap(), text);
    }
}

#[test]
fn sends_each_kind_of_value() {
    let Some(mut db) = connect() else { return };
    assert_eq!(select(&mut db, "select ", i64::MIN.into(), "::int8"), Value::Int(i64::MIN));
    assert_eq!(select(&mut db, "select not ", true.into(), ""), Value::Bool(false));
    assert_eq!(select(&mut db, "select ", Value::Null, "::int"), Value::Null);
    assert_eq!(select(&mut db, "select ", Value::Null, "::text is null"), Value::Bool(true));
    assert_eq!(select(&mut db, "select '' = ", "".into(), ""), Value::Bool(true));
    let large = "é".repeat(5_000_000);
    assert_eq!(select(&mut db, "select ", large.as_str().into(), "::text"), Value::Text(large));
}

#[test]
fn reads_many_rows_and_none() {
    let Some(mut db) = connect() else { return };
    let rows = db.query(&Sql::new("select n, repeat('x', n % 100) as t from generate_series(1, 50000) n")).unwrap();
    assert_eq!(rows.len(), 50000);
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(row.int("n"), Ok(index as i64 + 1));
        assert_eq!(row.text("t").unwrap().len(), (index + 1) % 100);
    }
    assert!(db.query(&Sql::new("select 1 where false")).unwrap().is_empty());
    assert!(db.query(&Sql::new("")).unwrap().is_empty());
    assert_eq!(db.query(&Sql::new("select")).unwrap().len(), 1, "a row of no columns");
}

#[test]
fn goes_on_after_errors() {
    let Some(mut db) = connect() else { return };
    db.execute(&Sql::new("create temp table keys (id int primary key check (id > 0))")).unwrap();
    assert_eq!(db.execute(&Sql::new("insert into keys values (1), (2)")), Ok(2));
    for (text, code) in [
        ("insert into keys values (1)", "23505"),
        ("insert into keys values (0)", "23514"),
        ("selec 1", "42601"),
        ("select * from nowhere", "42P01"),
        ("select 1; select 2", "42601"), // The extended protocol takes one statement.
        ("select 1 / (id - 1) from keys", "22012"),
        ("select $1::int", "08P01"),
    ] {
        assert_eq!(db.query(&Sql::new(text)).unwrap_err().code, code, "{text}");
        assert_eq!(db.query(&Sql::new("select 5 as n")).unwrap()[0].int("n"), Ok(5));
    }
    assert_eq!(db.execute(&Sql::new("update keys set id = id + 10")), Ok(2));
    assert_eq!(db.execute(&Sql::new("delete from keys where id = 99")), Ok(0));
    assert_eq!(db.query(&Sql::new("copy keys from stdin")).unwrap_err().code, "0A000");
    assert!(db.is_closed());
}

#[test]
fn runs_scripts() {
    let Some(mut db) = connect() else { return };
    db.run_script("create temp table a (n int); insert into a values (1); select * from a; insert into a values (2);")
        .unwrap();
    db.run_script("").unwrap();
    // The statements of one script are one transaction.
    let error = db.run_script("insert into a values (3); insert into nowhere values (1);").unwrap_err();
    assert_eq!(error.code, "42P01");
    assert_eq!(db.query(&Sql::new("select n from a")).unwrap().len(), 2);
}

#[test]
fn transactions_commit_and_roll_back() {
    let Some(mut db) = connect() else { return };
    db.execute(&Sql::new("create temp table t (n int)")).unwrap();
    let insert = Sql::new("insert into t values (1)");
    let count = |db: &mut Db| db.query(&Sql::new("select n from t")).unwrap().len();

    assert_eq!(db.transaction(|db| db.execute(&insert)), Ok(1));
    assert_eq!(count(&mut db), 1);
    let failed = db.transaction(|db| {
        db.execute(&insert)?;
        db.execute(&Sql::new("select * from nowhere"))
    });
    assert_eq!(failed.unwrap_err().code, "42P01");
    assert_eq!((count(&mut db), db.in_transaction()), (1, false));

    // Here the caller overlooks an error. Postgres answers the commit with a rollback and no error.
    let overlooked = db.transaction(|db| {
        db.execute(&insert)?;
        let _ = db.execute(&Sql::new("select * from nowhere"));
        Ok(())
    });
    assert_eq!(overlooked.unwrap_err().code, "40000");
    assert_eq!((count(&mut db), db.in_transaction()), (1, false));

    db.begin().unwrap();
    assert_eq!(db.begin().unwrap_err().code, "25001");
    db.execute(&insert).unwrap();
    db.rollback().unwrap();
    db.rollback().unwrap();
    assert_eq!(db.commit().unwrap_err().code, "25P01");
    assert_eq!(count(&mut db), 1);
}

#[test]
fn a_slow_statement_times_out() {
    let Some(url) = url() else { return };
    let mut db = Db::connect(&format!("{url}?timeout=1")).unwrap();
    let start = Instant::now();
    assert_eq!(db.query(&Sql::new("select pg_sleep(20)")).unwrap_err().code, "08006");
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(db.is_closed());
}

fn backend(db: &mut Db) -> i64 {
    db.query(&Sql::new("select pg_backend_pid() as pid")).unwrap()[0].int("pid").unwrap()
}

#[test]
fn the_pool_lends_and_limits() {
    let Some(url) = url() else { return };
    let pool = Pool::new(&url, 2).with_wait(Duration::from_millis(200));
    let mut first = pool.get().unwrap();
    let pid = backend(&mut first);
    let second = pool.get().unwrap();
    let start = Instant::now();
    assert_eq!(pool.get().unwrap_err().code, "53300");
    assert!(start.elapsed() >= Duration::from_millis(200));
    drop(first);
    assert_eq!(backend(&mut pool.get().unwrap()), pid, "the same connection again");
    drop(second);

    // Someone who waits gets one as soon as it is returned.
    let pool = Pool::new(&url, 1);
    let held = pool.get().unwrap();
    let other = pool.clone();
    let waiter = thread::spawn(move || backend(&mut other.get().unwrap()));
    thread::sleep(Duration::from_millis(100));
    drop(held);
    waiter.join().unwrap();
}

#[test]
fn the_pool_serves_many_threads() {
    let Some(url) = url() else { return };
    let pool = Pool::new(&url, 3);
    let mut threads = Vec::new();
    for number in 0..12i64 {
        let pool = pool.clone();
        threads.push(thread::spawn(move || {
            for round in 0..25i64 {
                let mut db = pool.get().unwrap();
                let wanted = number * 1000 + round;
                assert_eq!(select(&mut db, "select ", wanted.into(), "::int8"), Value::Int(wanted));
            }
        }));
    }
    for thread in threads {
        thread.join().unwrap();
    }
}

#[test]
fn the_pool_rolls_back_and_drops_broken_connections() {
    let Some(url) = url() else { return };
    let pool = Pool::new(&url, 1);
    let mut db = pool.get().unwrap();
    let pid = backend(&mut db);
    db.execute(&Sql::new("create temp table left_open (n int)")).unwrap();
    db.begin().unwrap();
    db.execute(&Sql::new("insert into left_open values (1)")).unwrap();
    drop(db);
    let mut db = pool.get().unwrap();
    assert_eq!(backend(&mut db), pid);
    assert!(!db.in_transaction());
    assert!(db.query(&Sql::new("select n from left_open")).unwrap().is_empty());

    // One that failed in a transaction comes back clean too.
    db.begin().unwrap();
    db.execute(&Sql::new("select * from nowhere")).unwrap_err();
    drop(db);
    let mut db = pool.get().unwrap();
    assert_eq!(backend(&mut db), pid);

    // The server ends this session while it is idle, so the pool opens another.
    drop(db);
    let mut other = Db::connect(&url).unwrap();
    let mut sql = Sql::new("select pg_terminate_backend(");
    sql.bind(pid.into());
    sql.push(", 5000)");
    other.query(&sql).unwrap();
    let mut db = pool.get().unwrap();
    assert_ne!(backend(&mut db), pid);

    // And while it is lent.
    assert!(db.query(&Sql::new("select pg_terminate_backend(pg_backend_pid())")).is_err());
    drop(db);
    backend(&mut pool.get().unwrap());
}

#[test]
fn authenticates_by_scram_and_not_by_older_ways() {
    let Some(url) = url() else { return };
    if std::env::var("COIL_TEST_HAS_AUTH_ROLES").is_err() {
        eprintln!("skipped, since COIL_TEST_HAS_AUTH_ROLES is not set");
        return;
    }
    let mut db = Db::connect(&url).unwrap();
    db.run_script(
        "drop role if exists coil_scram, coil_md5, coil_password;
         create role coil_scram login password 'p@ss:w/rd';
         create role coil_password login password 'secret';
         set password_encryption = 'md5';
         create role coil_md5 login password 'secret';",
    )
    .unwrap();

    let mut scram = Db::connect(&url.replace("postgres@", "coil_scram:p%40ss%3Aw%2Frd@")).unwrap();
    let rows = scram.query(&Sql::new("select current_user::text as u")).unwrap();
    assert_eq!(rows[0].text("u").unwrap(), "coil_scram");
    let error = |login: &str| Db::connect(&url.replace("postgres@", login)).unwrap_err();
    assert_eq!(error("coil_scram:wrong@").code, "28P01");
    assert_eq!(error("coil_scram:@").code, "28P01");
    assert!(error("coil_scram@").message.contains("has none"));
    assert!(error("coil_md5:secret@").message.contains("MD5"));
    assert!(error("coil_password:secret@").message.contains("cleartext"));
    let (server, _) = url.rsplit_once('/').unwrap();
    assert_eq!(Db::connect(&format!("{server}/nowhere")).unwrap_err().code, "3D000");
}
