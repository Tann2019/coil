//! `coil serve`: builds and runs the app, and does so again when a file changes.

use crate::app::App;
use crate::backend::{self, Backend, Mode};
use crate::finding::Finding;
use crate::{Done, Failure};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};

const POLL: Duration = Duration::from_millis(300);
/// An editor may write several files, so a build waits until nothing has changed for this long.
const SETTLE: Duration = Duration::from_millis(60);
const FIRST_WAIT: Duration = Duration::from_millis(500);
const LONGEST_WAIT: Duration = Duration::from_secs(10);

/// A file's path, when it changed and its size.
type Files = Vec<(PathBuf, Option<SystemTime>, u64)>;

pub fn run(app: &App, port: u16, backend: Backend) -> Done {
    let mut server = Server::new(app, port);
    let mut files = settled(app);
    println!("Building {}", app.name);
    server.rebuild(app, backend);
    loop {
        sleep(POLL);
        if watched(app) != files {
            files = settled(app);
            println!("Building again");
            // The app may have changed its settings too.
            match App::open(&app.root) {
                Ok(app) => server.rebuild(&app, backend),
                Err(message) => eprintln!("error: {message}"),
            }
        }
        server.keep_alive(app);
    }
}

/// The files as they are once nobody is writing them. A change during the build that follows then shows as a difference.
fn settled(app: &App) -> Files {
    let mut files = watched(app);
    loop {
        sleep(SETTLE);
        let now = watched(app);
        if now == files {
            return files;
        }
        files = now;
    }
}

fn watched(app: &App) -> Files {
    let mut files = Vec::new();
    for name in ["src", "views", "Cargo.toml", "coil.toml", ".env"] {
        add_files(&app.root.join(name), &mut files);
    }
    add_files(&app.framework.join("crates"), &mut files);
    // We write this one.
    files.retain(|it| it.0 != app.root.join("src/views.rs"));
    files.sort();
    files
}

fn add_files(path: &Path, files: &mut Files) {
    let Ok(about) = fs::metadata(path) else {
        return;
    };
    if about.is_dir() {
        for entry in fs::read_dir(path).into_iter().flatten().flatten() {
            if entry.file_name() != "target" {
                add_files(&entry.path(), files);
            }
        }
    } else {
        files.push((path.to_path_buf(), about.modified().ok(), about.len()));
    }
}

struct Server {
    port: u16,
    /// A copy of the app's program, so that a build can replace the original while this runs.
    program: PathBuf,
    child: Option<Child>,
    started: Instant,
    /// How long to wait before the next start, after the app stopped by itself.
    wait: Duration,
    restart_at: Option<Instant>,
}

impl Server {
    fn new(app: &App, port: u16) -> Server {
        let name = format!("{}-{port}{}", app.name, std::env::consts::EXE_SUFFIX);
        Server {
            port,
            program: app.private().join("run").join(name),
            child: None,
            started: Instant::now(),
            wait: FIRST_WAIT,
            restart_at: None,
        }
    }

    /// Builds the app and runs the new one. If that fails, the old one goes on.
    fn rebuild(&mut self, app: &App, backend: Backend) {
        let began = Instant::now();
        let result = match app.compile_views() {
            Ok(_) => backend::build(app, backend, Mode::Dev).and_then(|program| self.replace(app, &program)),
            Err(findings) => {
                findings.iter().for_each(|it: &Finding| eprintln!("{it}"));
                Err(Failure::Silent)
            }
        };
        match result {
            Ok(()) => println!("Built in {:.1} s", began.elapsed().as_secs_f64()),
            Err(failure) => {
                if let Failure::Error(message) | Failure::Usage(message) = failure {
                    eprintln!("error: {message}");
                }
                let then =
                    if self.child.is_some() { "still running the last good build" } else { "waiting for a change" };
                eprintln!("The build failed; {then}");
            }
        }
    }

    fn replace(&mut self, app: &App, program: &Path) -> Done {
        let failed = |error| format!("can't copy the program to {}: {error}", self.program.display());
        let folder = self.program.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(folder).map_err(failed)?;
        let next = self.program.with_extension("next");
        fs::copy(program, &next).map_err(failed)?;
        // Windows can't replace a program that runs, so the old one stops first.
        stop(&mut self.child);
        fs::rename(&next, &self.program).map_err(failed)?;
        self.wait = FIRST_WAIT;
        self.start(app);
        Ok(())
    }

    fn start(&mut self, app: &App) {
        self.restart_at = None;
        self.started = Instant::now();
        let mut command = Command::new(&self.program);
        command.args(["serve", "--port", &self.port.to_string()]).current_dir(&app.root).envs(app.env());
        end_with_us(&mut command);
        match command.spawn() {
            Ok(child) => self.child = Some(child),
            Err(error) => eprintln!("error: can't run {}: {error}", self.program.display()),
        }
    }

    /// Starts the app again if it stopped, after a wait that doubles each time.
    fn keep_alive(&mut self, app: &App) {
        if let Some(child) = &mut self.child {
            let Ok(Some(status)) = child.try_wait() else {
                return;
            };
            self.child = None;
            if self.started.elapsed() > LONGEST_WAIT {
                self.wait = FIRST_WAIT;
            }
            eprintln!("The app stopped ({status}); starting it again in {:.1} s", self.wait.as_secs_f64());
            self.restart_at = Some(Instant::now() + self.wait);
            self.wait = (self.wait * 2).min(LONGEST_WAIT);
        } else if self.restart_at.is_some_and(|it| it <= Instant::now()) {
            self.start(app);
        }
    }
}

fn stop(child: &mut Option<Child>) {
    if let Some(mut child) = child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Has the system end the app when `coil serve` ends in whatever way, so that nothing keeps the port.
#[cfg(target_os = "linux")]
fn end_with_us(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    const PR_SET_PDEATHSIG: i32 = 1;
    const SIGKILL: u64 = 9;
    unsafe extern "C" {
        fn prctl(option: i32, ...) -> i32;
    }
    // SAFETY: the closure runs in the new process and makes one system call, with no allocation or lock.
    unsafe {
        command.pre_exec(|| {
            prctl(PR_SET_PDEATHSIG, SIGKILL);
            Ok(())
        });
    }
}

#[cfg(not(target_os = "linux"))]
fn end_with_us(_: &mut Command) {}
