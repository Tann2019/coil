use coil_crypto::{hex, sha256};
use coil_pg::{Db, DbError, Sql, Value};
use std::fs;
use std::io;
use std::time::Duration;

/// How long one file, or the wait for another process's migration, may take.
const TIMEOUT: Duration = Duration::from_secs(3600);

struct Migration {
    name: String,
    script: String,
    sha256: String,
}

/// Applies the files `NNNN_name.sql` of a folder that this database doesn't have yet, in order, and gives their names.
///
/// - Each runs in a transaction of its own, so a file that fails leaves nothing behind. The ones before it stay.
/// - If a file that was applied has changed since, nothing runs and the error names it. Line endings don't count.
/// - Two processes can call this at once. The second waits, and then finds nothing to do.
/// - A file can't hold `begin` or `commit`, nor a statement that can't run in a transaction, as
///   `create index concurrently` can't.
///
/// It leaves the connection with a timeout of an hour, so don't pass one from a pool.
pub fn migrate(db: &mut Db, folder: &str) -> Result<Vec<String>, DbError> {
    let migrations = read_folder(folder)?;
    db.set_timeout(TIMEOUT)?;
    // The number only has to differ from other uses of such locks. It is "coil" in ASCII.
    db.query(&Sql::new("select pg_advisory_lock(1668245868)"))?;
    let result = apply_all(db, &migrations);
    // If this fails, the connection is closed, and that frees the lock.
    let _ = db.query(&Sql::new("select pg_advisory_unlock(1668245868)"));
    result
}

fn apply_all(db: &mut Db, migrations: &[Migration]) -> Result<Vec<String>, DbError> {
    db.run_script(
        "create table if not exists coil_migrations (
            name text primary key,
            sha256 text not null,
            applied_at timestamptz not null default now()
        )",
    )?;
    let mut applied = Vec::new();
    for row in &db.query(&Sql::new("select name, sha256 from coil_migrations"))? {
        applied.push((row.text("name")?, row.text("sha256")?));
    }

    let mut waiting = Vec::new();
    for migration in migrations {
        match applied_sha256(&applied, &migration.name) {
            None => waiting.push(migration),
            Some(sha256) if sha256 == migration.sha256.as_str() => {}
            Some(_) => {
                let message = format!("{} has changed since it was applied. Write a new migration", migration.name);
                return Err(DbError::new("55000", &message));
            }
        }
    }

    let mut names = Vec::new();
    for migration in waiting {
        if let Err(error) = apply(db, migration) {
            let _ = db.rollback();
            return Err(DbError::new(&error.code, &format!("{}: {}", migration.name, error.message)));
        }
        names.push(migration.name.clone());
    }
    Ok(names)
}

fn applied_sha256<'a>(applied: &'a [(String, String)], name: &str) -> Option<&'a str> {
    for (known, sha256) in applied {
        if known.as_str() == name {
            return Some(sha256.as_str());
        }
    }
    None
}

fn apply(db: &mut Db, migration: &Migration) -> Result<(), DbError> {
    db.begin()?;
    db.run_script(&migration.script)?;
    if !db.in_transaction() {
        return Err(DbError::new("25P01", "the file ends its own transaction, so it may be applied and isn't recorded"));
    }
    let mut sql = Sql::new("insert into coil_migrations (name, sha256) values (");
    sql.bind(Value::from(migration.name.as_str()));
    sql.push(", ");
    sql.bind(Value::from(migration.sha256.as_str()));
    sql.push(")");
    db.execute(&sql)?;
    db.commit()
}

fn read_folder(folder: &str) -> Result<Vec<Migration>, DbError> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder).map_err(|error| unreadable(folder, &error))? {
        let entry = entry.map_err(|error| unreadable(folder, &error))?;
        let Ok(name) = entry.file_name().into_string() else {
            return Err(bad_name("a file whose name is not UTF-8"));
        };
        // Other files, such as a README, may lie beside them.
        if name.ends_with(".sql") {
            check_name(&name)?;
            names.push(name);
        }
    }
    names.sort();
    check_numbers(&names)?;

    let mut migrations = Vec::new();
    for name in names {
        let path = format!("{folder}/{name}");
        let text = fs::read_to_string(path.as_str()).map_err(|error| unreadable(&path, &error))?;
        // Git may change line endings, and a Windows editor may add a byte order mark.
        let script = text.replace("\r\n", "\n");
        let script = script.strip_prefix('\u{feff}').unwrap_or(&script).to_string();
        let sha256 = hex(&sha256(script.as_bytes()));
        migrations.push(Migration { name, script, sha256 });
    }
    Ok(migrations)
}

/// Four digits, `_`, and letters, digits and `_`. A file that fits less well is an error, or it could be skipped unseen.
fn check_name(name: &str) -> Result<(), DbError> {
    let stem = name.strip_suffix(".sql").unwrap_or(name);
    let Some((number, rest)) = stem.split_once('_') else {
        return Err(bad_name(name));
    };
    let has_number = number.len() == 4 && number.bytes().all(|byte| byte.is_ascii_digit());
    let has_rest = !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    if has_number && has_rest { Ok(()) } else { Err(bad_name(name)) }
}

/// Two files with one number have no clear order.
fn check_numbers(sorted_names: &[String]) -> Result<(), DbError> {
    let mut last = "";
    for name in sorted_names {
        let number = match name.split_once('_') {
            Some((number, _)) => number,
            None => "",
        };
        if number == last {
            return Err(DbError::new("58000", &format!("two migrations have the number {number}")));
        }
        last = number;
    }
    Ok(())
}

fn bad_name(name: &str) -> DbError {
    DbError::new("58000", &format!("bad migration name: {name}. It has to be like 0001_create_posts.sql"))
}

fn unreadable(path: &str, error: &io::Error) -> DbError {
    DbError::new("58030", &format!("can't read {path}: {error}"))
}
