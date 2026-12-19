//! Tests against a real Postgres, at COIL_TEST_DATABASE_URL. Without it they do nothing. See coil_pg's `with_postgres.sh`.

use coil_model::{Db, Sql, Value, migrate, model};
use std::fs;
use std::path::PathBuf;
use std::thread;

model! {
    #[table = "posts"]
    pub struct Post {
        pub id: i64,
        pub title: String,
        pub views: i32,
        pub is_draft: bool,
        pub r#type: Option<String>,
        pub created_at: String,
    }
}

model! {
    #[table = "coil_schema.tags"]
    struct Tag {
        id: i64,
        name: Option<String>,
    }
}

fn url() -> Option<String> {
    let url = std::env::var("COIL_TEST_DATABASE_URL").ok();
    if url.is_none() {
        eprintln!("skipped, since COIL_TEST_DATABASE_URL is not set");
    }
    url
}

/// A connection with a table `posts` of its own.
fn connect() -> Option<Db> {
    let mut db = Db::connect(&url()?).unwrap();
    db.run_script(
        "create temp table posts (
            id int8 generated always as identity primary key,
            title text not null,
            views int4 not null default 0,
            is_draft bool not null default true,
            \"type\" text,
            created_at timestamptz not null default now(),
            secret text not null default 'not in the model'
        )",
    )
    .unwrap();
    Some(db)
}

#[test]
fn creates_finds_updates_and_deletes() {
    let Some(mut db) = connect() else { return };
    let db = &mut db;
    let post = Post::create(db, &[("title", "Hello".into()), ("type", "news".into())]).unwrap();
    assert_eq!((post.id, post.title.as_str(), post.views, post.is_draft), (1, "Hello", 0, true));
    assert_eq!(post.r#type.as_deref(), Some("news"));
    assert!(post.created_at.starts_with("20"), "the SQL default");

    assert_eq!(Post::find(db, 1).unwrap(), Some(post.clone()));
    assert_eq!(Post::find(db, 2).unwrap(), None);
    assert_eq!(Post::all(db).unwrap(), [post]);

    let changes = [("title", "Bye".into()), ("is_draft", false.into()), ("type", Value::Null)];
    assert!(Post::update(db, 1, &changes).unwrap());
    let post = Post::find(db, 1).unwrap().unwrap();
    assert_eq!((post.title.as_str(), post.is_draft, post.r#type), ("Bye", false, None));
    assert!(!Post::update(db, 2, &[("title", "x".into())]).unwrap());
    assert_eq!((Post::update(db, 1, &[]), Post::update(db, 2, &[])), (Ok(true), Ok(false)));

    assert_eq!(Post::create(db, &[]).unwrap_err().code, "23502", "a title is required");
    assert_eq!(Post::create(db, &[("title", "a".into()), ("title", "b".into())]).unwrap_err().code, "42701");
    assert!(Post::delete(db, 1).unwrap());
    assert!(!Post::delete(db, 1).unwrap());
}

#[test]
fn hostile_names_and_values_do_no_harm() {
    let Some(mut db) = connect() else { return };
    let db = &mut db;
    let hostile = "x'); drop table posts; --";
    let post = Post::create(db, &[("title", hostile.into())]).unwrap();
    assert_eq!(post.title, hostile);
    assert!(Post::update(db, post.id, &[("type", "\", secret = 'x".into())]).unwrap());
    assert_eq!(Post::query().filter("title", "=", hostile.into()).get(db).unwrap().len(), 1);
    assert_eq!(Post::query().filter("title", "=", "' or 1=1 --".into()).get(db).unwrap().len(), 0);

    // `secret` is a column of the table, and not of the model.
    for column in ["secret", "title\" = 'x' --", "title) values ('x'); drop table posts; --", "nope"] {
        assert_eq!(Post::create(db, &[("title", "a".into()), (column, "b".into())]).unwrap_err().code, "42703");
        assert_eq!(Post::update(db, 1, &[(column, "b".into())]).unwrap_err().code, "42703");
        assert_eq!(Post::query().filter(column, "=", "b".into()).get(db).unwrap_err().code, "42703");
        assert_eq!(Post::query().filter(column, "=", "b".into()).count(db).unwrap_err().code, "42703");
        assert_eq!(Post::query().order_by(column).first(db).unwrap_err().code, "42703");
    }
    assert_eq!(Post::query().count(db), Ok(1));
    let secret = db.query(&Sql::new("select secret from posts")).unwrap()[0].text("secret").unwrap();
    assert_eq!(secret, "not in the model");
}

#[test]
fn filters_orders_and_pages() {
    let Some(mut db) = connect() else { return };
    let db = &mut db;
    for number in 1..=45 {
        let title = format!("Post {number:02}");
        let kind = if number % 2 == 0 { Some("even") } else { None };
        Post::create(db, &[("title", title.into()), ("views", number.into()), ("type", kind.into())]).unwrap();
    }
    let views = |posts: Vec<Post>| posts.into_iter().map(|post| post.views).collect::<Vec<i32>>();

    assert_eq!(Post::query().count(db), Ok(45));
    assert_eq!(Post::query().filter("views", "<=", 10.into()).filter("type", "=", "even".into()).count(db), Ok(5));
    assert_eq!(Post::query().filter("type", "=", Value::Null).count(db), Ok(23));
    assert_eq!(Post::query().filter("type", "<>", Value::Null).count(db), Ok(22));
    assert_eq!(Post::query().filter("title", "ilike", "POST 4%".into()).count(db), Ok(6));

    let newest = Post::query().order_by_desc("views").limit(3);
    assert_eq!(views(newest.get(db).unwrap()), [45, 44, 43]);
    assert_eq!(newest.first(db).unwrap().unwrap().views, 45);
    assert_eq!(newest.count(db), Ok(45), "the limit doesn't count");
    assert!(Post::query().filter("views", ">", 45.into()).first(db).unwrap().is_none());

    assert_eq!(views(Post::query().page(1, 20).get(db).unwrap()), (1..=20).collect::<Vec<i32>>());
    assert_eq!(views(Post::query().page(3, 20).get(db).unwrap()), [41, 42, 43, 44, 45]);
    assert!(Post::query().page(4, 20).get(db).unwrap().is_empty());
    assert!(Post::query().page(i64::MAX, 20).get(db).unwrap().is_empty());
    assert_eq!(Post::query().limit(-1).get(db).unwrap_err().code, "2201W");
}

#[test]
fn a_table_may_have_a_schema() {
    let Some(mut db) = connect() else { return };
    db.run_script(
        "drop schema if exists coil_schema cascade; create schema coil_schema;
         create table coil_schema.tags (id int8 generated always as identity, name text)",
    )
    .unwrap();
    let tag = Tag::create(&mut db, &[]).unwrap();
    assert_eq!((tag.id, tag.name), (1, None));
    db.run_script("drop schema coil_schema cascade").unwrap();
}

/// A new database, and a new folder for migrations.
struct Place {
    url: String,
    folder: PathBuf,
}

impl Place {
    fn new(name: &'static str) -> Option<Place> {
        let url = url()?;
        let mut admin = Db::connect(&url).unwrap();
        for before in ["drop database if exists ", "create database "] {
            let mut sql = Sql::new(before);
            sql.push(name);
            admin.execute(&sql).unwrap();
        }
        let folder = std::env::temp_dir().join(format!("{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let (server, _) = url.rsplit_once('/').unwrap();
        Some(Place { url: format!("{server}/{name}"), folder })
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.folder.join(name), text).unwrap();
    }

    fn migrate(&self) -> Result<Vec<String>, coil_model::DbError> {
        migrate(&mut Db::connect(&self.url).unwrap(), self.folder.to_str().unwrap())
    }

    fn has_table(&self, name: &str) -> bool {
        let mut sql = Sql::new("select to_regclass(");
        sql.bind(name.into());
        sql.push(") is not null as found");
        Db::connect(&self.url).unwrap().query(&sql).unwrap()[0].bool("found").unwrap()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

#[test]
fn migrates_in_order_and_once() {
    let Some(place) = Place::new("coil_migrate_order") else { return };
    place.write("0002_fill.sql", "insert into a values (1); insert into a values (2);");
    place.write("0001_create.sql", "create table a (n int);\r\ncreate table b (n int);\r\n");
    place.write("README.md", "not a migration");
    assert_eq!(place.migrate().unwrap(), ["0001_create.sql", "0002_fill.sql"]);
    assert!(place.migrate().unwrap().is_empty());

    place.write("0003_more.sql", "\u{feff}create table c (n int)");
    place.write("0001_create.sql", "create table a (n int);\ncreate table b (n int);\n"); // Only its line endings changed.
    assert_eq!(place.migrate().unwrap(), ["0003_more.sql"]);

    place.write("0001_create.sql", "create table a (n int8);");
    place.write("0004_never.sql", "create table d (n int)");
    let error = place.migrate().unwrap_err();
    assert_eq!(error.code, "55000");
    assert!(error.message.starts_with("0001_create.sql has changed"), "{}", error.message);
    assert!(!place.has_table("d"), "nothing runs after that");
}

#[test]
fn a_failed_migration_leaves_nothing() {
    let Some(place) = Place::new("coil_migrate_failure") else { return };
    place.write("0001_good.sql", "create table good (n int)");
    place.write("0002_bad.sql", "create table half (n int); insert into nowhere values (1);");
    place.write("0003_later.sql", "create table later (n int)");
    let mut db = Db::connect(&place.url).unwrap();
    let error = migrate(&mut db, place.folder.to_str().unwrap()).unwrap_err();
    assert_eq!(error.code, "42P01");
    assert!(error.message.starts_with("0002_bad.sql: "), "{}", error.message);
    assert!(!db.in_transaction());
    assert!(place.has_table("good") && !place.has_table("half") && !place.has_table("later"));

    // The lock is free again, though that connection is still open.
    place.write("0002_bad.sql", "create table half (n int)");
    assert_eq!(place.migrate().unwrap(), ["0002_bad.sql", "0003_later.sql"]);

    place.write("0004_commit.sql", "create table early (n int); commit;");
    assert_eq!(place.migrate().unwrap_err().code, "25P01");
}

#[test]
fn two_migrations_at_once_apply_each_file_once() {
    let Some(place) = Place::new("coil_migrate_race") else { return };
    place.write("0001_slow.sql", "create table a (n int); select pg_sleep(0.3); insert into a values (1);");
    place.write("0002_next.sql", "insert into a values (2);");
    let applied = thread::scope(|scope| {
        let threads: Vec<_> = (0..4).map(|_| scope.spawn(|| place.migrate().unwrap().len())).collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).sum::<usize>()
    });
    assert_eq!(applied, 2);
    let rows = Db::connect(&place.url).unwrap().query(&Sql::new("select n from a")).unwrap();
    assert_eq!(rows.len(), 2);
}

#[test]
fn refuses_bad_folders() {
    let Some(place) = Place::new("coil_migrate_names") else { return };
    for name in ["1_short.sql", "0001.sql", "0001_.sql", "00001_long.sql", "0001_a b.sql", "create.sql", "000x_a.sql"] {
        place.write(name, "select 1");
        let error = place.migrate().unwrap_err();
        assert_eq!(error.code, "58000", "{name}");
        assert!(error.message.contains(name));
        fs::remove_file(place.folder.join(name)).unwrap();
    }
    place.write("0001_a.sql", "select 1");
    place.write("0001_b.sql", "select 1");
    assert!(place.migrate().unwrap_err().message.contains("two migrations have the number 0001"));
    let error = migrate(&mut Db::connect(&place.url).unwrap(), "/no/such/folder").unwrap_err();
    assert_eq!(error.code, "58030");
}
