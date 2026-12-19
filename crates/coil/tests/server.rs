//! The server, over real sockets on a port that Linux picks.

use coil::Server;
use coil::prelude::*;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::thread;
use std::time::{Duration, Instant};

fn home(ctx: &mut Ctx) -> Reply {
    Ok(Response::text(&format!("hello {}", ctx.request.peer)))
}

fn echo(ctx: &mut Ctx) -> Reply {
    Ok(Response::status(200).with_body(ctx.request.body.clone()))
}

fn large(_: &mut Ctx) -> Reply {
    Ok(Response::status(200).with_body(vec![b'x'; 5_000_000]))
}

coil::routes! {
    get  "/"      => home;
    post "/echo"  => echo, [NoCsrf];
    get  "/large" => large;
}

fn start(server: Server) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let app = App::new(routes()).with_secret(&[7; 32]).with_public("does/not/exist");
    thread::spawn(move || server.run(app, listener));
    address
}

fn quick() -> Server {
    Server {
        threads: 4,
        idle: Duration::from_millis(600),
        head: Duration::from_millis(400),
        body: Duration::from_millis(400),
        ..Server::default()
    }
}

fn connect(address: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect(address).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    stream
}

/// Reads one response: its head, and as much body as its length says.
fn read_one(stream: &mut TcpStream) -> (String, Vec<u8>) {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        assert_eq!(stream.read(&mut byte).unwrap(), 1, "it ended after {:?}", String::from_utf8_lossy(&head));
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).unwrap();
    let length = head.lines().find_map(|line| line.strip_prefix("content-length: ")).map_or(0, |text| text.parse().unwrap());
    let mut body = vec![0; length];
    stream.read_exact(&mut body).unwrap();
    (head, body)
}

/// Sends all of this, and gives everything that comes back until the server closes.
fn exchange(address: SocketAddr, bytes: &[u8]) -> String {
    let mut stream = connect(address);
    stream.write_all(bytes).unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    String::from_utf8_lossy(&answer).into_owned()
}

#[test]
fn keeps_a_connection_for_several_requests() {
    let mut stream = connect(start(quick()));
    for _ in 0..3 {
        stream.write_all(b"GET / HTTP/1.1\r\nHost: a\r\n\r\n").unwrap();
        let (head, body) = read_one(&mut stream);
        assert!(head.starts_with("HTTP/1.1 200 OK\r\n") && head.contains("connection: keep-alive\r\n"), "{head}");
        assert_eq!(body, b"hello 127.0.0.1");
    }
    // In pieces, and with the next request right behind the body.
    stream.write_all(b"POST /echo HTTP/1.1\r\nHost: a\r\nContent-Le").unwrap();
    thread::sleep(Duration::from_millis(50));
    stream.write_all(b"ngth: 5\r\n\r\nhe").unwrap();
    thread::sleep(Duration::from_millis(50));
    stream.write_all(b"lloGET / HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n").unwrap();
    assert_eq!(read_one(&mut stream).1, b"hello");
    let (head, _) = read_one(&mut stream);
    assert!(head.contains("connection: close\r\n"));
    assert_eq!(stream.read(&mut [0]).unwrap(), 0);
}

#[test]
fn closes_after_enough_requests() {
    let address = start(Server { requests: 2, ..quick() });
    let answer = exchange(address, &b"GET / HTTP/1.1\r\nHost: a\r\n\r\n".repeat(3));
    assert_eq!(answer.matches("HTTP/1.1 200 OK").count(), 2, "{answer}");
    assert!(answer.contains("connection: close"));
}

#[test]
fn head_gets_the_length_and_no_body() {
    let answer = exchange(start(quick()), b"HEAD / HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n");
    assert!(answer.contains("content-length: 15\r\n") && answer.ends_with("\r\n\r\n"), "{answer}");
}

#[test]
fn refuses_bad_requests_and_closes() {
    let address = start(quick());
    let cases: [(&[u8], &str); 4] = [
        (b"GET / HTTP/1.1\nHost: a\n\n", "HTTP/1.1 400 "),
        (b"POST /echo HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\nGET / HTTP/1.1\r\nHost: a\r\n\r\n", "HTTP/1.1 501 "),
        (b"POST /echo HTTP/1.1\r\nHost: a\r\nContent-Length: 2000000\r\n\r\n", "HTTP/1.1 413 "),
        (&[b'a'; 20_000], "HTTP/1.1 431 "),
    ];
    for (bytes, expected) in cases {
        let answer = exchange(address, bytes);
        assert!(answer.starts_with(expected), "{answer}");
        assert_eq!(answer.matches("HTTP/1.1 ").count(), 1);
        assert!(answer.contains("connection: close\r\n") && answer.contains("content-security-policy: "));
    }
}

#[test]
fn a_slow_client_is_cut_off() {
    let address = start(quick());
    // One byte at a time would never hit a timeout for each read.
    let mut stream = connect(address);
    let started = Instant::now();
    let mut writer = stream.try_clone().unwrap();
    let drip = thread::spawn(move || {
        for byte in b"GET / HTTP/1.1\r\nHost: a\r\nX: ".iter().chain([b'a'; 200].iter()) {
            if writer.write_all(&[*byte]).is_err() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
    });
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    assert!(answer.starts_with("HTTP/1.1 408 "), "{answer}");
    assert!(started.elapsed() < Duration::from_secs(3));
    drop(stream);
    drip.join().unwrap();

    // So is one that never sends its body, and one that says nothing just ends.
    let answer = exchange(address, b"POST /echo HTTP/1.1\r\nHost: a\r\nContent-Length: 5\r\n\r\nab");
    assert!(answer.starts_with("HTTP/1.1 408 "), "{answer}");
    assert_eq!(exchange(address, b""), "");
}

#[test]
fn idle_connections_give_way_to_others() {
    let address = start(Server { idle: Duration::from_secs(60), ..quick() });
    // These take all 4 threads, and say nothing more.
    let mut idle = Vec::new();
    for _ in 0..4 {
        let mut stream = connect(address);
        stream.write_all(b"GET / HTTP/1.1\r\nHost: a\r\n\r\n").unwrap();
        read_one(&mut stream);
        idle.push(stream);
    }
    let started = Instant::now();
    let answer = exchange(address, b"GET / HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n");
    assert!(answer.starts_with("HTTP/1.1 200 "));
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn tells_a_waiting_client_to_send_its_body() {
    let mut stream = connect(start(quick()));
    stream.write_all(b"POST /echo HTTP/1.1\r\nHost: a\r\nExpect: 100-continue\r\nContent-Length: 3\r\n\r\n").unwrap();
    assert_eq!(read_one(&mut stream).0, "HTTP/1.1 100 Continue\r\n\r\n");
    stream.write_all(b"abc").unwrap();
    assert_eq!(read_one(&mut stream).1, b"abc");
}

#[test]
fn survives_clients_that_leave() {
    let address = start(Server { threads: 1, ..quick() });
    for _ in 0..5 {
        let mut stream = connect(address);
        stream.write_all(b"GET /large HTTP/1.1\r\nHost: a\r\n\r\n").unwrap();
        drop(stream);
        let mut half = connect(address);
        half.write_all(b"GET / HT").unwrap();
        half.shutdown(Shutdown::Both).unwrap();
    }
    let mut stream = connect(address);
    stream.write_all(b"GET /large HTTP/1.1\r\nHost: a\r\n\r\n").unwrap();
    assert_eq!(read_one(&mut stream).1.len(), 5_000_000);
}

/// Takes every thread with clients that stop after these bytes, and gives how long another client has to wait.
fn wait_behind(server: Server, bytes: &[u8]) -> Duration {
    let threads = server.threads;
    let address = start(server);
    let mut held = Vec::new();
    for _ in 0..threads {
        let mut stream = connect(address);
        stream.write_all(bytes).unwrap();
        held.push(stream);
    }
    thread::sleep(Duration::from_millis(300));
    let started = Instant::now();
    let answer = exchange(address, b"GET / HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n");
    assert!(answer.starts_with("HTTP/1.1 200 "), "{answer}");
    started.elapsed()
}

#[test]
fn slow_clients_give_way_when_every_thread_is_taken() {
    let patient = Server { threads: 4, ..Server::default() };
    let cases: [&[u8]; 3] = [
        b"GET / HTTP/1.1\r\nHost: a\r\n",
        b"POST /echo HTTP/1.1\r\nHost: a\r\nContent-Length: 1048576\r\n\r\n",
        // These never read their 5 MB.
        b"GET /large HTTP/1.1\r\nHost: a\r\n\r\n",
    ];
    thread::scope(|scope| {
        for bytes in cases {
            let server = patient.clone();
            scope.spawn(move || {
                let waited = wait_behind(server, bytes);
                assert!(waited < Duration::from_secs(5), "{waited:?} for {:?}", String::from_utf8_lossy(bytes));
            });
        }
    });
}

#[test]
fn one_address_cannot_keep_every_thread() {
    let address = start(Server { threads: 4, per_address: 2, ..Server::default() });
    let mut held = Vec::new();
    for _ in 0..3 {
        let mut stream = connect(address);
        stream.write_all(b"GET / HTTP/1.1\r\n").unwrap();
        held.push(stream);
    }
    thread::sleep(Duration::from_millis(200));
    // The fourth fills the server, so it gets nothing, and at once.
    let started = Instant::now();
    let mut stream = connect(address);
    assert_eq!(stream.read(&mut [0]).unwrap_or(0), 0);
    assert!(started.elapsed() < Duration::from_secs(1));
}
