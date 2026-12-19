//! A Postgres of the app's own, for development: `coil db:start` and `coil db:stop`.

use crate::Done;
use crate::app::App;
use std::env;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const ADDRESS: &str = "127.0.0.1";
const PORT: u16 = 54329;
const USER: &str = "coil";

/// Only this computer can connect, and only with the password, since anyone with an account here could otherwise.
const CONFIG: &str = "
# Written by `coil db:start`.
listen_addresses = '127.0.0.1'
unix_socket_directories = ''
";

/// COIL_PG_PORT, so that several apps can have their databases running at once.
fn port(app: &App) -> Result<u16, String> {
    match app.setting("COIL_PG_PORT") {
        None => Ok(PORT),
        Some(text) => text.parse().map_err(|_| format!("COIL_PG_PORT is {text}, which isn't a port")),
    }
}

/// `.coil/pg`, or COIL_PG_DATA for an app on a drive that Postgres can't use.
fn data(app: &App) -> PathBuf {
    app.setting("COIL_PG_DATA").map_or_else(|| app.private().join("pg"), |it| app.root.join(it))
}

fn password_file(app: &App) -> PathBuf {
    app.private().join("pg-password")
}

/// The URL of the app's own database, if it has one.
pub fn url(app: &App) -> Option<String> {
    if !data(app).join("PG_VERSION").is_file() {
        return None;
    }
    let password = fs::read_to_string(password_file(app)).ok()?;
    Some(format!("postgres://{USER}:{}@{ADDRESS}:{}/postgres", password.trim(), port(app).ok()?))
}

pub fn start(app: &App) -> Done {
    let port = port(app)?;
    let data = data(app);
    if !data.join("PG_VERSION").is_file() {
        create(app, &data)?;
    } else if is_running(app, &data)? {
        println!("Postgres is already running");
        return say_url(app);
    }

    let log = app.private().join("pg.log");
    let mut command = tool(app, "pg_ctl")?;
    command.arg("start").arg("-w").arg("-D").arg(&data).arg("-l").arg(&log).arg("-o").arg(format!("-p {port}"));
    // The server keeps running, so it can't have our output open.
    let status = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    if !status.map_err(|error| format!("can't run pg_ctl: {error}"))?.success() {
        let text = fs::read_to_string(&log).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        let last = lines[lines.len().saturating_sub(8)..].join("\n");
        let hint = if last.contains("Address already in use") {
            format!(
                "\nAnother program has port {port}. If that is another app's database, stop it with `coil db:stop` there, or \
                 set COIL_PG_PORT in this app's .env to another port."
            )
        } else {
            String::new()
        };
        return Err(format!("Postgres didn't start. The end of {}:\n{last}{hint}", log.display()).into());
    }
    println!("Postgres is running");
    say_url(app)
}

pub fn stop(app: &App) -> Done {
    let data = data(app);
    if !data.join("PG_VERSION").is_file() || !is_running(app, &data)? {
        println!("Postgres isn't running");
        return Ok(());
    }
    run(tool(app, "pg_ctl")?.arg("stop").arg("-w").args(["-m", "fast"]).arg("-D").arg(&data), "pg_ctl")?;
    println!("Postgres has stopped");
    Ok(())
}

fn say_url(app: &App) -> Done {
    println!("{}", url(app).ok_or_else(|| format!("{} is missing", password_file(app).display()))?);
    if env::var_os("COIL_DATABASE_URL").is_some() {
        println!("COIL_DATABASE_URL is set, so the app uses that one instead");
    }
    Ok(())
}

fn is_running(app: &App, data: &Path) -> Result<bool, String> {
    let output = tool(app, "pg_ctl")?.arg("status").arg("-D").arg(data).output();
    Ok(output.map_err(|error| format!("can't run pg_ctl: {error}"))?.status.success())
}

/// Makes the folder of data. A folder that was left half made is in the way, so that has a message of its own.
fn create(app: &App, data: &Path) -> Result<(), String> {
    let is_empty = fs::read_dir(data).map_or(true, |mut it| it.next().is_none());
    if !is_empty {
        return Err(format!("{} has no database in it; delete that folder and try again", data.display()));
    }
    let failed = |error| format!("can't write to {}: {error}", app.private().display());
    fs::create_dir_all(app.private()).map_err(failed)?;
    let password = random_hex(16).ok_or("can't read /dev/urandom for a password")?;
    write_private(&password_file(app), &password).map_err(failed)?;

    let mut command = tool(app, "initdb")?;
    command.arg("-D").arg(data).args(["-U", USER, "--auth=scram-sha-256", "--encoding=UTF8", "--locale=C"]);
    command.arg("--pwfile").arg(password_file(app));
    if let Err(message) = run(&mut command, "initdb") {
        let hint = if message.contains("permissions") {
            "\nPostgres needs a folder that only you can read, which a Windows drive in WSL can't be. Set \
             COIL_PG_DATA in .env to one in your Linux home folder, such as /home/you/.coil/blog."
        } else {
            ""
        };
        return Err(format!("{message}{hint}"));
    }
    let config = data.join("postgresql.conf");
    let text = fs::read_to_string(&config).map_err(failed)?;
    fs::write(&config, text + CONFIG).map_err(failed)
}

fn run(command: &mut Command, name: &str) -> Result<(), String> {
    let output = command.output().map_err(|error| format!("can't run {name}: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!("{name} failed:\n{}", String::from_utf8_lossy(&output.stderr).trim_end()))
}

/// One of Postgres's programs, from COIL_PG_BIN or from PATH.
fn tool(app: &App, name: &str) -> Result<Command, String> {
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    let chosen = app.setting("COIL_PG_BIN");
    let path = match &chosen {
        Some(folder) => Some(Path::new(folder).join(&file)).filter(|it| it.is_file()),
        None => {
            let folders = env::var_os("PATH").unwrap_or_default();
            env::split_paths(&folders).map(|it| it.join(&file)).find(|it| it.is_file())
        }
    };
    match (path, chosen) {
        (Some(path), _) => Ok(Command::new(path)),
        (None, Some(folder)) => Err(format!("COIL_PG_BIN is {folder}, and there is no {name} in it")),
        (None, None) => {
            Err(format!("{name} isn't on PATH; install Postgres, or set COIL_PG_BIN to the folder that has {name}"))
        }
    }
}

/// Random bytes as hex, where the system has `/dev/urandom`.
pub fn random_hex(count: usize) -> Option<String> {
    let mut bytes = vec![0; count];
    File::open("/dev/urandom").ok()?.read_exact(&mut bytes).ok()?;
    Some(bytes.iter().map(|it| format!("{it:02x}")).collect())
}

/// Writes a file that only its owner can read, where the system has that.
pub fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let mut options = File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(path)?, text.as_bytes())
}
