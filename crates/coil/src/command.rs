//! An app's command line: `serve`, `routes`, `migrate` and `schema`.

use crate::app::{Secret, setting};
use crate::{App, Error, Route, Server, json_string};
use coil_pg::{Db, DbError, Row, Sql};
use std::env;
use std::io::{self, Write};
use std::net::TcpListener;

const USAGE: &str = "usage:
  serve [--host 127.0.0.1] [--port 8000] [--threads 64]
  routes [--json]
  migrate
  schema [--json]";

/// Where `migrate` looks, from the app's folder.
const MIGRATIONS: &str = "database/migrations";

/// Why a command failed: the message and the program's exit code.
type Failure = (String, i32);

impl App {
    /// Does what the program's arguments say, and ends the program.
    pub fn run(self) {
        let arguments: Vec<String> = env::args().skip(1).collect();
        let code = match self.command(&arguments) {
            Ok(text) => {
                let _ = io::stdout().write_all(text.as_bytes());
                0
            }
            Err((message, code)) => {
                let _ = writeln!(io::stderr(), "{message}");
                code
            }
        };
        std::process::exit(code)
    }

    /// Runs a command, and gives what it prints.
    fn command(self, arguments: &[String]) -> Result<String, Failure> {
        let Some((name, options)) = arguments.split_first() else {
            return Err((USAGE.to_string(), 2));
        };
        match name.as_str() {
            "serve" => self.serve(options),
            "routes" => {
                let as_json = json_option(options)?;
                Ok(if as_json { routes_json(&self.routes) } else { routes_text(&self.routes) })
            }
            "migrate" => {
                no_options(options)?;
                self.migrate()
            }
            "schema" => {
                let as_json = json_option(options)?;
                self.schema(as_json)
            }
            _ => Err((format!("there is no command {name}\n{USAGE}"), 2)),
        }
    }

    fn serve(self, options: &[String]) -> Result<String, Failure> {
        let mut host = "127.0.0.1".to_string();
        let mut port = setting("COIL_PORT", 8000).map_err(|reason| (reason, 2))?;
        let mut threads = setting("COIL_THREADS", 64).map_err(|reason| (reason, 2))?;
        let mut rest = options.iter();
        while let Some(option) = rest.next() {
            let value = rest.next().ok_or_else(|| (format!("{option} needs a value\n{USAGE}"), 2))?;
            match option.as_str() {
                "--host" => host = value.clone(),
                "--port" => port = number(option, value)?,
                "--threads" => threads = number(option, value)?,
                _ => return Err((format!("there is no option {option}\n{USAGE}"), 2)),
            }
        }
        let port = u16::try_from(port).map_err(|_| (format!("{port} isn't a port"), 2))?;

        match &self.secret_is {
            Secret::Given => {}
            Secret::Random => say("COIL_SECRET isn't set, so every login ends when this server restarts"),
            Secret::Bad(reason) => return Err((reason.to_string(), 1)),
        }
        let listener = TcpListener::bind((host.as_str(), port))
            .map_err(|error| (format!("can't listen on {host}:{port}: {error}"), 1))?;
        if let Ok(address) = listener.local_addr() {
            say(&format!("listening on http://{address}"));
        }
        let threads = threads.clamp(1, 1024);
        let per_address = setting("COIL_PER_ADDRESS", (threads / 2).max(8)).map_err(|reason| (reason, 2))?;
        let server = Server { threads, per_address, ..Server::default() };
        server.run(self, listener).map_err(|error| (format!("can't start a thread: {error}"), 1))?;
        Ok(String::new())
    }

    fn connect(&self) -> Result<Db, Failure> {
        match &self.database_url {
            Some(url) => Db::connect(url).map_err(failed),
            None => Err(("COIL_DATABASE_URL isn't set".to_string(), 1)),
        }
    }

    fn migrate(&self) -> Result<String, Failure> {
        let mut db = self.connect()?;
        let names = coil_model::migrate(&mut db, MIGRATIONS).map_err(failed)?;
        if names.is_empty() {
            return Ok("Nothing to migrate.\n".to_string());
        }
        let mut out = String::new();
        for name in names {
            out.push_str(&format!("Migrated {name}\n"));
        }
        Ok(out)
    }

    fn schema(&self, as_json: bool) -> Result<String, Failure> {
        let mut db = self.connect()?;
        let columns = read_columns(&mut db).map_err(failed)?;
        Ok(if as_json { schema_json(&columns) } else { schema_text(&columns) })
    }
}

fn failed(error: DbError) -> Failure {
    (Error::Db(error).to_string(), 1)
}

fn say(message: &str) {
    let _ = writeln!(io::stdout(), "coil: {message}");
}

fn number(option: &str, value: &str) -> Result<usize, Failure> {
    match value.parse::<usize>() {
        Ok(number) => Ok(number),
        Err(_) => Err((format!("{option} needs a number, not {value}"), 2)),
    }
}

fn json_option(options: &[String]) -> Result<bool, Failure> {
    match options {
        [] => Ok(false),
        [only] if only.as_str() == "--json" => Ok(true),
        _ => Err((USAGE.to_string(), 2)),
    }
}

fn no_options(options: &[String]) -> Result<(), Failure> {
    if options.is_empty() { Ok(()) } else { Err((USAGE.to_string(), 2)) }
}

fn routes_text(routes: &[Route]) -> String {
    let mut out = String::new();
    for route in routes {
        out.push_str(&format!("{:<8}{:<32}{}", route.method.as_str(), route.pattern, route.name));
        for guard in route.guards {
            out.push_str(&format!(" [{}]", guard.as_str()));
        }
        out.push('\n');
    }
    out
}

/// `[{"method":"GET","pattern":"/posts","name":"posts::index","guards":["Auth"]}]`
fn routes_json(routes: &[Route]) -> String {
    let mut items: Vec<String> = Vec::new();
    for route in routes {
        let mut guards: Vec<String> = Vec::new();
        for guard in route.guards {
            guards.push(json_string(guard.as_str()));
        }
        items.push(format!(
            "{{\"method\":{},\"pattern\":{},\"name\":{},\"guards\":[{}]}}",
            json_string(route.method.as_str()),
            json_string(route.pattern),
            json_string(route.name),
            guards.join(","),
        ));
    }
    format!("[{}]\n", items.join(","))
}

struct Column {
    table: String,
    name: String,
    kind: String,
    nullable: bool,
}

/// The casts are since `information_schema` has types of its own.
const COLUMNS: &str = "SELECT c.table_name::text AS table_name, c.column_name::text AS column_name, \
     c.data_type::text AS data_type, c.is_nullable::text AS is_nullable \
     FROM information_schema.columns c \
     JOIN information_schema.tables t ON t.table_schema = c.table_schema AND t.table_name = c.table_name \
     WHERE c.table_schema = current_schema() AND t.table_type = 'BASE TABLE' \
     ORDER BY c.table_name, c.ordinal_position";

fn read_columns(db: &mut Db) -> Result<Vec<Column>, DbError> {
    let mut columns = Vec::new();
    for row in db.query(&Sql::new(COLUMNS))? {
        columns.push(read_column(&row)?);
    }
    Ok(columns)
}

fn read_column(row: &Row) -> Result<Column, DbError> {
    Ok(Column {
        table: row.text("table_name")?,
        name: row.text("column_name")?,
        kind: row.text("data_type")?,
        nullable: row.text("is_nullable")? == "YES",
    })
}

fn schema_text(columns: &[Column]) -> String {
    let mut out = String::new();
    let mut table = "";
    for column in columns {
        if column.table != table {
            table = &column.table;
            out.push_str(&format!("{table}\n"));
        }
        let null = if column.nullable { " null" } else { "" };
        out.push_str(&format!("  {:<24}{}{null}\n", column.name, column.kind));
    }
    out
}

/// `{"tables":[{"name":"posts","columns":[{"name":"id","type":"bigint","nullable":false}]}]}`
fn schema_json(columns: &[Column]) -> String {
    let mut out = String::from("{\"tables\":[");
    let mut table: Option<&str> = None;
    for column in columns {
        if table == Some(column.table.as_str()) {
            out.push(',');
        } else {
            out.push_str(if table.is_some() { "]}," } else { "" });
            out.push_str(&format!("{{\"name\":{},\"columns\":[", json_string(&column.table)));
            table = Some(&column.table);
        }
        out.push_str(&format!(
            "{{\"name\":{},\"type\":{},\"nullable\":{}}}",
            json_string(&column.name),
            json_string(&column.kind),
            column.nullable,
        ));
    }
    out.push_str(if table.is_some() { "]}]}\n" } else { "]}\n" });
    out
}

#[cfg(all(test, not(feature = "rattle")))]
mod tests {
    use super::*;
    use crate::{Ctx, Guard, Method, Reply, Response};

    fn ok(_: &mut Ctx) -> Reply {
        Ok(Response::status(200))
    }

    fn routes() -> Vec<Route> {
        vec![
            Route { method: Method::Get, pattern: "/posts", name: "posts::index", handler: ok, guards: &[] },
            Route { method: Method::Post, pattern: "/posts", name: "posts::store", handler: ok, guards: &[Guard::Auth, Guard::NoCsrf] },
        ]
    }

    fn run(arguments: &[&str]) -> Result<String, Failure> {
        let arguments: Vec<String> = arguments.iter().map(|text| text.to_string()).collect();
        App::new(routes()).command(&arguments)
    }

    #[test]
    fn lists_routes() {
        let json = "[{\"method\":\"GET\",\"pattern\":\"/posts\",\"name\":\"posts::index\",\"guards\":[]},\
                    {\"method\":\"POST\",\"pattern\":\"/posts\",\"name\":\"posts::store\",\"guards\":[\"Auth\",\"NoCsrf\"]}]\n";
        assert_eq!(run(&["routes", "--json"]).unwrap(), json);
        assert!(run(&["routes"]).unwrap().contains("posts::store [Auth] [NoCsrf]\n"));
        assert_eq!(routes_json(&[]), "[]\n");
    }

    #[test]
    fn refuses_bad_arguments() {
        for arguments in [
            &[][..], &["dance"], &["routes", "--xml"], &["migrate", "now"], &["serve", "--port"], &["serve", "--port", "x"],
            &["serve", "--port", "65536"], &["serve", "--speed", "9"],
        ] {
            assert_eq!(run(arguments).unwrap_err().1, 2, "{arguments:?}");
        }
    }

    #[test]
    fn writes_a_schema() {
        let column = |table: &str, name: &str, nullable| Column {
            table: table.to_string(),
            name: name.to_string(),
            kind: "bigint".to_string(),
            nullable,
        };
        assert_eq!(schema_json(&[]), "{\"tables\":[]}\n");
        let columns = [column("a", "id", false), column("a", "b", true), column("c", "id", false)];
        let expected = "{\"tables\":[{\"name\":\"a\",\"columns\":[{\"name\":\"id\",\"type\":\"bigint\",\"nullable\":false},\
                        {\"name\":\"b\",\"type\":\"bigint\",\"nullable\":true}]},\
                        {\"name\":\"c\",\"columns\":[{\"name\":\"id\",\"type\":\"bigint\",\"nullable\":false}]}]}\n";
        assert_eq!(schema_json(&columns), expected);
        assert!(schema_text(&columns).starts_with("a\n  id"));
    }
}
