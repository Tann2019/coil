//! The HTTP server: a few threads that each accept a connection and stay with it until it ends.

use crate::App;
use crate::app::report;
use crate::pages::{error_page, secure};
use coil_http::{Head, MAX_HEAD, Method, Request, Response, encode_path, parse_head, write_response};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// How often a thread that waits for a request looks whether it is needed elsewhere.
const GLANCE: Duration = Duration::from_millis(100);
/// How long a new connection may say nothing while others wait for a thread.
const GRACE: Duration = Duration::from_secs(1);
/// The slowest client that can still get a large file, in bytes a second.
const SLOWEST: u64 = 16 * 1024;
/// How long a client may take none of a response.
const STALL: Duration = Duration::from_secs(10);
/// While every thread is taken, a request or a response gets this long, plus 1 second for each `BRISK` bytes.
const HURRY: Duration = Duration::from_secs(2);
const BRISK: u64 = 64 * 1024;

/// The server's limits. Each time is for all of a step, and not for one read, so a client can't stretch it by sending a
/// byte at a time.
#[derive(Clone, Debug)]
pub struct Server {
    /// So many connections can be open at once. Others wait in the system's queue.
    pub threads: usize,
    /// While all threads are taken, a client with more connections than this gets no other. Behind a proxy every client
    /// has the proxy's address, so set it to `threads` there.
    pub per_address: usize,
    /// How long to wait for a request to start.
    pub idle: Duration,
    /// How long a request's head may take from its first byte.
    pub head: Duration,
    /// How long its body may take after that.
    pub body: Duration,
    /// How long a client may take to read a response, plus 1 second for each 16 KiB.
    pub write: Duration,
    /// After so many requests, a connection is closed.
    pub requests: usize,
}

impl Default for Server {
    fn default() -> Server {
        Server {
            threads: 64,
            per_address: 32,
            idle: Duration::from_secs(5),
            head: Duration::from_secs(10),
            body: Duration::from_secs(30),
            write: Duration::from_secs(30),
            requests: 100,
        }
    }
}

struct Shared {
    app: App,
    listener: TcpListener,
    limits: Server,
    /// How many threads have a connection.
    taken: AtomicUsize,
    /// The address of each of their clients.
    peers: Mutex<Vec<String>>,
}

/// Why a connection ends early.
enum Stop {
    /// The client left, or took too long to start.
    Quietly,
    /// With an error page for this status.
    Saying(u16),
}

enum Received {
    Bytes,
    Closed,
    Late,
}

impl Server {
    /// Answers the requests that come to a listener. It returns only if a thread can't start.
    pub fn run(self, app: App, listener: TcpListener) -> io::Result<()> {
        let count = self.threads.max(1);
        let shared = Arc::new(Shared { app, listener, limits: self, taken: AtomicUsize::new(0), peers: Mutex::new(Vec::new()) });
        let mut workers = Vec::new();
        for _ in 0..count {
            let shared = shared.clone();
            workers.push(thread::Builder::new().spawn(move || shared.work())?);
        }
        for worker in workers {
            let _ = worker.join();
        }
        Ok(())
    }
}

/// Ends the program if its thread panics. In Rattle a panic does that anyway, and rustc would go on with one thread less.
struct EndsWithPanic;

impl Drop for EndsWithPanic {
    fn drop(&mut self) {
        std::process::exit(101);
    }
}

impl Shared {
    fn work(&self) {
        let _guard = EndsWithPanic;
        loop {
            match self.listener.accept() {
                Ok((stream, peer)) => {
                    self.taken.fetch_add(1, Ordering::SeqCst);
                    let peer = peer.ip().to_string();
                    let count = self.enter(&peer);
                    if count <= self.limits.per_address || !self.is_full() {
                        self.talk(stream, &peer);
                    }
                    self.leave(&peer);
                    self.taken.fetch_sub(1, Ordering::SeqCst);
                }
                Err(error) => {
                    // Such as too many open files, which would fail again at once.
                    report(&format!("can't accept a connection: {error}"));
                    thread::sleep(GLANCE);
                }
            }
        }
    }

    /// Counts a client in, and gives how many connections it has now.
    fn enter(&self, peer: &str) -> usize {
        let mut peers = match self.peers.lock() {
            Ok(peers) => peers,
            Err(poison) => poison.into_inner(),
        };
        peers.push(peer.to_string());
        peers.iter().filter(|other| other.as_str() == peer).count()
    }

    fn leave(&self, peer: &str) {
        let mut peers = match self.peers.lock() {
            Ok(peers) => peers,
            Err(poison) => poison.into_inner(),
        };
        if let Some(at) = peers.iter().position(|other| other.as_str() == peer) {
            peers.swap_remove(at);
        }
    }

    /// Whether a step that moved so many bytes takes too long for a server whose threads are all taken.
    fn must_hurry(&self, started: Instant, moved: usize) -> bool {
        let allowed = HURRY.saturating_add(Duration::from_secs((moved as u64) / BRISK));
        started.elapsed() >= allowed && self.is_full()
    }

    /// Reads once. It looks up now and then, since others may come to need this thread.
    fn read_more(&self, stream: &mut TcpStream, buffer: &mut Vec<u8>, started: Instant, limit: Duration) -> Result<(), Stop> {
        let deadline = started + limit;
        loop {
            if self.must_hurry(started, buffer.len()) {
                return Err(Stop::Saying(408));
            }
            match receive(stream, buffer, deadline.min(Instant::now() + GLANCE)) {
                Received::Bytes => return Ok(()),
                Received::Closed => return Err(Stop::Quietly),
                Received::Late if Instant::now() + Duration::from_millis(1) >= deadline => return Err(Stop::Saying(408)),
                Received::Late => {}
            }
        }
    }

    /// Reads up to the end of a head, and leaves in the buffer what came after it.
    fn read_head(&self, stream: &mut TcpStream, buffer: &mut Vec<u8>) -> Result<(Request, usize), Stop> {
        let started = Instant::now();
        let mut seen: usize = 0;
        loop {
            // Only the end of a line can complete a head, so a client that sends a byte at a time costs little.
            let is_worth_it = buffer.get(seen..).is_some_and(|new| new.contains(&b'\n')) || buffer.len() > MAX_HEAD;
            seen = buffer.len();
            if is_worth_it {
                match parse_head(buffer) {
                    Head::Done { request, head_len, body_len } => {
                        buffer.drain(..head_len.min(seen));
                        return Ok((request, body_len));
                    }
                    Head::Bad(code) => return Err(Stop::Saying(code)),
                    Head::Partial => {}
                }
            }
            self.read_more(stream, buffer, started, self.limits.head)?;
        }
    }

    /// Whether every thread has a connection, so that a new one has to wait.
    fn is_full(&self) -> bool {
        self.taken.load(Ordering::SeqCst) >= self.limits.threads
    }

    fn talk(&self, mut stream: TcpStream, peer: &str) {
        let _ = stream.set_nodelay(true);
        // What came after the last request.
        let mut buffer: Vec<u8> = Vec::new();
        for count in 1..=self.limits.requests {
            let grace = if count == 1 { GRACE } else { Duration::ZERO };
            if buffer.is_empty() && !self.wait(&mut stream, &mut buffer, grace) {
                return;
            }
            let mut request = match self.read_request(&mut stream, &mut buffer) {
                Ok(request) => request,
                Err(Stop::Quietly) => return,
                Err(Stop::Saying(code)) => {
                    log("-", "-", code, Duration::ZERO, peer);
                    let page = write_response(&secure(error_page(code, "")), false, false);
                    if self.send(&mut stream, &page) {
                        linger(&mut stream);
                    }
                    return;
                }
            };

            request.peer = peer.to_string();
            let keeps = count < self.limits.requests && !wants_close(&request) && !self.is_full();
            let response = self.answer(request);
            if !self.send(&mut stream, &write_response(&response.0, response.1, keeps)) || !keeps {
                return;
            }
        }
    }

    /// The app's response, and whether to send only its head.
    fn answer(&self, request: Request) -> (Response, bool) {
        let started = Instant::now();
        let (method, path, peer) = (request.method, encode_path(&request.path), request.peer.clone());
        let response = self.app.handle(request);
        log(method.as_str(), &path, response.status, started.elapsed(), &peer);
        (response, method == Method::Head)
    }

    /// Waits for a request to start. It gives up early if another connection may need this thread.
    fn wait(&self, stream: &mut TcpStream, buffer: &mut Vec<u8>, grace: Duration) -> bool {
        let started = Instant::now();
        loop {
            match receive(stream, buffer, Instant::now() + GLANCE) {
                Received::Bytes => return true,
                Received::Closed => return false,
                Received::Late => {}
            }
            let waited = started.elapsed();
            if waited >= self.limits.idle || (self.is_full() && waited >= grace) {
                return false;
            }
        }
    }

    /// Takes one request out of the buffer, and reads what is missing of it.
    fn read_request(&self, stream: &mut TcpStream, buffer: &mut Vec<u8>) -> Result<Request, Stop> {
        let (mut request, body_len) = self.read_head(stream, buffer)?;
        if buffer.len() < body_len && asks_to_go_on(&request) && !self.send(stream, b"HTTP/1.1 100 Continue\r\n\r\n") {
            return Err(Stop::Quietly);
        }
        let started = Instant::now();
        while buffer.len() < body_len {
            self.read_more(stream, buffer, started, self.limits.body)?;
        }
        let rest = buffer.split_off(body_len);
        request.body = std::mem::replace(buffer, rest);
        Ok(request)
    }

    /// Whether all of it was sent.
    fn send(&self, stream: &mut TcpStream, bytes: &[u8]) -> bool {
        let extra = Duration::from_secs((bytes.len() as u64) / SLOWEST);
        let started = Instant::now();
        let deadline = started + self.limits.write.saturating_add(extra);
        let mut progress = started;
        let mut sent: usize = 0;
        while let Some(rest) = bytes.get(sent..) {
            if rest.is_empty() {
                return true;
            }
            let Some(left) = time_left(deadline) else {
                return false;
            };
            // The system takes the first megabytes at once, so the average alone would be kind to a client that reads nothing.
            let stall = if self.is_full() { HURRY } else { STALL };
            if progress.elapsed() >= stall || self.must_hurry(started, sent) {
                return false;
            }
            if stream.set_write_timeout(Some(left.min(GLANCE))).is_err() {
                return false;
            }
            match stream.write(rest) {
                Ok(0) => return false,
                Ok(count) => {
                    sent = sent.saturating_add(count);
                    progress = Instant::now();
                }
                Err(error) => match error.kind() {
                    ErrorKind::Interrupted | ErrorKind::WouldBlock | ErrorKind::TimedOut => {}
                    _ => return false,
                },
            }
        }
        false
    }
}

/// Reads once, and waits until the deadline at most.
fn receive(stream: &mut TcpStream, buffer: &mut Vec<u8>, deadline: Instant) -> Received {
    let mut chunk = [0u8; 8192];
    loop {
        let Some(left) = time_left(deadline) else {
            return Received::Late;
        };
        if stream.set_read_timeout(Some(left)).is_err() {
            return Received::Closed;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return Received::Closed,
            Ok(count) => {
                buffer.extend_from_slice(chunk.get(..count).unwrap_or(&[]));
                return Received::Bytes;
            }
            Err(error) => match error.kind() {
                ErrorKind::Interrupted => {}
                ErrorKind::WouldBlock | ErrorKind::TimedOut => return Received::Late,
                _ => return Received::Closed,
            },
        }
    }
}

/// The time until a deadline, if there is at least a millisecond. A timeout of zero would mean for ever.
fn time_left(deadline: Instant) -> Option<Duration> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left < Duration::from_millis(1) { None } else { Some(left) }
}

/// Reads for a moment what the client still sends. Closing at once could reset the connection, and then the client may
/// never see the error.
fn linger(stream: &mut TcpStream) {
    if stream.shutdown(Shutdown::Write).is_err() {
        return;
    }
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        let mut dropped: Vec<u8> = Vec::new();
        match receive(stream, &mut dropped, deadline) {
            Received::Bytes => {}
            Received::Closed | Received::Late => return,
        }
    }
}

fn wants_close(request: &Request) -> bool {
    let Some(value) = request.header("connection") else {
        return false;
    };
    value.split(',').any(|word| word.trim().eq_ignore_ascii_case("close"))
}

fn asks_to_go_on(request: &Request) -> bool {
    request.header("expect").is_some_and(|value| value.eq_ignore_ascii_case("100-continue"))
}

/// One line for each request, with no query, since that may hold a secret. The path is encoded, so it can't fake a line.
fn log(method: &str, path: &str, status: u16, took: Duration, peer: &str) {
    let _ = writeln!(io::stdout(), "{method} {path} {status} {}ms {peer}", took.as_millis());
}
