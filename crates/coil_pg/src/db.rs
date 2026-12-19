use crate::error::{DbError, is_timeout};
use crate::protocol::{self, Auth, Column, Message};
use crate::scram::{self, Scram};
use crate::sql::Sql;
use crate::url::{self, Config};
use crate::value::Row;
use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The most that one result may hold, so that a missing `limit` can't use up the memory.
const MAX_RESULT: usize = 256 * 1024 * 1024;
/// What a row and a value take at least, beyond their text.
const ROW_COST: usize = 64;
const CELL_COST: usize = 32;

const MAX_STARTUP_MESSAGES: usize = 1000;
const CHUNK: usize = 16 * 1024;
/// A connection keeps a buffer of up to this size between statements.
const MAX_KEPT_BUFFER: usize = 1024 * 1024;

/// One connection.
///
/// An error in a statement leaves it usable. After a lost connection, a timeout or a breach of the protocol it is closed,
/// and every later call gives an error.
pub struct Db {
    /// `None` once it is closed.
    stream: Option<TcpStream>,
    /// What was read and not yet used starts at `at`.
    input: Vec<u8>,
    at: usize,
    /// The transaction's status from the last `ReadyForQuery`.
    status: u8,
    /// How long one statement may take.
    timeout: Duration,
    /// When the current one has to be done.
    deadline: Instant,
}

/// How a statement fails.
enum Failure {
    /// The server refused it, and is ready for the next one.
    Refused(DbError),
    /// The connection can't be used any more.
    Broken(DbError),
}

struct Outcome {
    rows: Vec<Row>,
    tag: String,
}

impl Db {
    /// Connects to `postgres://user:pass@host:port/name`.
    ///
    /// It takes the options `connect_timeout` (5 by default) and `timeout` (30, for each statement), in seconds.
    /// The server has to let the user in by `trust` or `scram-sha-256`.
    pub fn connect(url: &str) -> Result<Db, DbError> {
        Db::open(&url::parse(url)?)
    }

    pub(crate) fn open(config: &Config) -> Result<Db, DbError> {
        let stream = dial(config)?;
        let mut db = Db::closed();
        db.stream = Some(stream);
        db.set_timeout(config.connect_timeout)?;
        db.deadline = Instant::now() + db.timeout;
        db.start(config)?;
        db.set_timeout(config.timeout)?;
        Ok(db)
    }

    /// A connection that was never open.
    pub(crate) fn closed() -> Db {
        let timeout = Duration::from_secs(30);
        Db { stream: None, input: Vec::new(), at: 0, status: b'I', timeout, deadline: Instant::now() }
    }

    /// Sets how long each statement may take from now on, with its whole result. The most is a day.
    pub fn set_timeout(&mut self, timeout: Duration) -> Result<(), DbError> {
        self.timeout = timeout.min(Duration::from_secs(24 * 60 * 60));
        let stream = self.open_stream()?;
        stream.set_write_timeout(Some(timeout)).map_err(|error| DbError::lost(&error))
    }

    /// Runs one statement and gives its rows.
    pub fn query(&mut self, sql: &Sql) -> Result<Vec<Row>, DbError> {
        let outcome = self.run(&protocol::extended_query(sql)?)?;
        Ok(outcome.rows)
    }

    /// Runs one statement and gives how many rows it changed.
    pub fn execute(&mut self, sql: &Sql) -> Result<u64, DbError> {
        let outcome = self.run(&protocol::extended_query(sql)?)?;
        Ok(protocol::affected_rows(&outcome.tag))
    }

    /// Runs a text of several statements, and drops any rows.
    ///
    /// Only for migration files and the like, since the text is trusted whole. Never build it from a request's data.
    pub fn run_script(&mut self, script: &str) -> Result<(), DbError> {
        self.run(&protocol::simple_query(script)?)?;
        Ok(())
    }

    pub fn begin(&mut self) -> Result<(), DbError> {
        // The server would only warn, and the inner commit would then end the outer transaction.
        if self.in_transaction() {
            return Err(DbError::new("25001", "a transaction is already open"));
        }
        self.execute(&Sql::new("begin"))?;
        Ok(())
    }

    /// Gives an error if a statement had failed, since then the server rolls back and nothing is saved.
    pub fn commit(&mut self) -> Result<(), DbError> {
        if !self.in_transaction() {
            return Err(DbError::new("25P01", "no transaction is open"));
        }
        let outcome = self.run(&protocol::extended_query(&Sql::new("commit"))?)?;
        if outcome.tag.as_str() != "COMMIT" {
            return Err(DbError::new("40000", "the transaction was rolled back, since a statement in it had failed"));
        }
        Ok(())
    }

    /// Does nothing if no transaction is open.
    pub fn rollback(&mut self) -> Result<(), DbError> {
        if self.in_transaction() {
            self.execute(&Sql::new("rollback"))?;
        }
        Ok(())
    }

    /// Runs `work` in a transaction, which is rolled back if that gives an error.
    pub fn transaction<T, F: FnOnce(&mut Db) -> Result<T, DbError>>(&mut self, work: F) -> Result<T, DbError> {
        self.begin()?;
        match work(self) {
            Ok(value) => {
                self.commit()?;
                Ok(value)
            }
            Err(error) => {
                // If this fails too, the connection is closed, and the server rolls back by itself.
                let _ = self.rollback();
                Err(error)
            }
        }
    }

    /// Whether a transaction is open, even one that has failed.
    pub fn in_transaction(&self) -> bool {
        self.status != b'I'
    }

    pub fn is_closed(&self) -> bool {
        self.stream.is_none()
    }

    /// Whether an idle connection still looks usable, without a round trip. An idle client hears from the server mostly
    /// when that closes the connection, so one with anything to read isn't trusted.
    pub(crate) fn is_quiet(&self) -> bool {
        let Some(stream) = &self.stream else {
            return false;
        };
        if self.unread() > 0 || stream.set_nonblocking(true).is_err() {
            return false;
        }
        let mut byte = [0u8; 1];
        let is_quiet = match stream.peek(&mut byte) {
            Ok(_) => false,
            Err(error) => error.kind() == ErrorKind::WouldBlock,
        };
        stream.set_nonblocking(false).is_ok() && is_quiet
    }

    fn close(&mut self) {
        self.stream = None;
        self.input = Vec::new();
        self.at = 0;
        self.status = b'I';
    }

    fn open_stream(&mut self) -> Result<&mut TcpStream, DbError> {
        match &mut self.stream {
            Some(stream) => Ok(stream),
            None => Err(DbError::new("08003", "the connection to the database is closed")),
        }
    }

    /// Sends the first message, and answers the server until it is ready.
    fn start(&mut self, config: &Config) -> Result<(), DbError> {
        self.send(&protocol::startup(&config.user, &config.database)?)?;
        let mut scram: Option<Scram> = None;
        let mut is_accepted = false;
        for _ in 0..MAX_STARTUP_MESSAGES {
            match self.receive()? {
                Message::Auth(_) if is_accepted => return Err(DbError::protocol("a second authentication")),
                Message::Auth(Auth::Done) => {
                    check_finished(&scram)?;
                    is_accepted = true;
                }
                Message::Auth(Auth::Sasl(mechanisms)) if scram.is_none() => {
                    scram = Some(self.start_scram(config, &mechanisms)?);
                }
                Message::Auth(Auth::SaslContinue(challenge)) => {
                    let answer = started(&mut scram)?.answer(&challenge)?;
                    self.send(&protocol::sasl_next(&answer)?)?;
                }
                Message::Auth(Auth::SaslFinal(last)) => started(&mut scram)?.check(&last)?,
                Message::Auth(Auth::Unsupported(code)) => return Err(unsupported_auth(code)),
                Message::Ready(status) if is_accepted => {
                    self.status = status;
                    return Ok(());
                }
                Message::Error(error) => return Err(error),
                Message::Other => {}
                _ => return Err(DbError::protocol("an unexpected message while connecting")),
            }
        }
        Err(DbError::protocol("too many messages while connecting"))
    }

    fn start_scram(&mut self, config: &Config, mechanisms: &[String]) -> Result<Scram, DbError> {
        let Some(password) = &config.password else {
            return Err(DbError::new("28000", "the server wants a password, and the database URL has none"));
        };
        let mut is_offered = false;
        for mechanism in mechanisms {
            if mechanism.as_str() == scram::MECHANISM {
                is_offered = true;
            }
        }
        if !is_offered {
            return Err(DbError::new("28000", "the server does not offer SCRAM-SHA-256"));
        }
        let random = match coil_crypto::random_bytes(18) {
            Ok(random) => random,
            Err(error) => return Err(DbError::new("58030", &format!("can't get random bytes: {error}"))),
        };
        let scram = Scram::new("", password, &coil_crypto::base64(&random));
        self.send(&protocol::sasl_first(scram::MECHANISM, &scram.first_message())?)?;
        Ok(scram)
    }

    fn run(&mut self, request: &[u8]) -> Result<Outcome, DbError> {
        match self.exchange(request) {
            Ok(outcome) => Ok(outcome),
            Err(Failure::Refused(error)) => Err(error),
            Err(Failure::Broken(error)) => {
                self.close();
                Err(error)
            }
        }
    }

    /// Sends a request, and reads until the server is ready for the next one, even after an error.
    fn exchange(&mut self, request: &[u8]) -> Result<Outcome, Failure> {
        self.deadline = Instant::now() + self.timeout;
        self.send(request).map_err(Failure::Broken)?;
        let mut outcome = Outcome { rows: Vec::new(), tag: String::new() };
        let mut columns = Columns::new(Vec::new());
        let mut refusal: Option<DbError> = None;
        let mut has_ended = false;
        let mut size = 0usize;
        loop {
            let message = match self.receive() {
                Ok(message) => message,
                // The server closes the connection after its worst errors, and then the first error says why.
                Err(error) => return Err(Failure::Broken(refusal.unwrap_or(error))),
            };
            match message {
                Message::Columns(list) => columns = Columns::new(list),
                Message::Row(cells) => {
                    size = size.saturating_add(cost(&cells));
                    if size > MAX_RESULT {
                        return Err(Failure::Broken(DbError::new("54000", "a result is over 256 MiB, so add a limit")));
                    }
                    outcome.rows.push(columns.to_row(cells).map_err(Failure::Broken)?);
                }
                Message::Complete(tag) => {
                    outcome.tag = tag;
                    has_ended = true;
                }
                Message::Error(error) => {
                    if refusal.is_none() {
                        refusal = Some(error);
                    }
                }
                Message::Ready(status) => {
                    self.status = status;
                    return match refusal {
                        Some(error) => Err(Failure::Refused(error)),
                        None if has_ended => Ok(outcome),
                        None => Err(Failure::Broken(DbError::protocol("the server was ready before its answer"))),
                    };
                }
                Message::Copy => {
                    return Err(Failure::Broken(DbError::new("0A000", "COPY to or from the client is not supported")));
                }
                Message::Other => {}
                Message::Auth(_) => return Err(Failure::Broken(DbError::protocol("a late authentication"))),
            }
        }
    }

    fn send(&mut self, bytes: &[u8]) -> Result<(), DbError> {
        self.open_stream()?.write_all(bytes).map_err(|error| DbError::lost(&error))
    }

    fn receive(&mut self) -> Result<Message, DbError> {
        let header = self.take(5)?;
        let (kind, length) = protocol::parse_header(&header)?;
        let body = self.take(length)?;
        protocol::parse_message(kind, &body)
    }

    fn unread(&self) -> usize {
        self.input.len().saturating_sub(self.at)
    }

    /// The next `count` bytes. Memory grows only as they arrive, whatever length the server claimed.
    fn take(&mut self, count: usize) -> Result<Vec<u8>, DbError> {
        while self.unread() < count {
            self.read_more()?;
        }
        let end = self.at.saturating_add(count);
        let bytes = match self.input.get(self.at..end) {
            Some(bytes) => bytes.to_vec(),
            None => return Err(DbError::protocol("a message is cut short")),
        };
        self.at = end;
        if self.unread() == 0 {
            self.at = 0;
            self.input.clear();
            if self.input.capacity() > MAX_KEPT_BUFFER {
                self.input = Vec::new();
            }
        }
        Ok(bytes)
    }

    fn read_more(&mut self) -> Result<(), DbError> {
        let mut chunk = [0u8; CHUNK];
        let deadline = self.deadline;
        let stream = self.open_stream()?;
        let count = loop {
            // For the whole answer, so that a server can't stretch it with a little at a time. Zero would mean for ever.
            let left = deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            stream.set_read_timeout(Some(left)).map_err(|error| DbError::lost(&error))?;
            match stream.read(&mut chunk) {
                Ok(count) => break count,
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(DbError::lost(&error)),
            }
        };
        if count == 0 {
            return Err(DbError::new("08006", "the database closed the connection"));
        }
        if self.at > 0 {
            // Little is left here, since a message that has fully arrived is used before the next read.
            self.input = match self.input.get(self.at..) {
                Some(rest) => rest.to_vec(),
                None => Vec::new(),
            };
            self.at = 0;
        }
        match chunk.get(..count) {
            Some(bytes) => self.input.extend_from_slice(bytes),
            None => return Err(DbError::new("08006", "a read gave a bad count")),
        }
        if Instant::now() > deadline {
            return Err(DbError::lost(&ErrorKind::TimedOut.into()));
        }
        Ok(())
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        // Without this the server may log a lost connection.
        if let Some(stream) = &mut self.stream {
            let _ = stream.write_all(&protocol::TERMINATE);
        }
    }
}

impl fmt::Debug for Db {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.is_closed() { "Db(closed)" } else { "Db(open)" })
    }
}

/// The columns of the current result.
struct Columns {
    names: Arc<Vec<String>>,
    type_ids: Vec<u32>,
}

impl Columns {
    fn new(list: Vec<Column>) -> Columns {
        let mut names = Vec::new();
        let mut type_ids = Vec::new();
        for column in list {
            names.push(column.name);
            type_ids.push(column.type_id);
        }
        Columns { names: Arc::new(names), type_ids }
    }

    fn to_row(&self, cells: Vec<Option<String>>) -> Result<Row, DbError> {
        if cells.len() != self.type_ids.len() {
            return Err(DbError::protocol("a row has another number of values than the result has columns"));
        }
        let mut values = Vec::new();
        for (type_id, cell) in self.type_ids.iter().zip(cells) {
            values.push(protocol::decode(*type_id, cell)?);
        }
        Ok(Row { columns: Arc::clone(&self.names), values })
    }
}

fn cost(cells: &[Option<String>]) -> usize {
    let mut size = ROW_COST;
    for cell in cells {
        let length = match cell {
            Some(text) => text.len(),
            None => 0,
        };
        size = size.saturating_add(CELL_COST).saturating_add(length);
    }
    size
}

fn started(scram: &mut Option<Scram>) -> Result<&mut Scram, DbError> {
    match scram {
        Some(scram) => Ok(scram),
        None => Err(DbError::protocol("SCRAM started in its middle")),
    }
}

/// A server that lets us in without its own proof may be a false one.
fn check_finished(scram: &Option<Scram>) -> Result<(), DbError> {
    match scram {
        Some(scram) if !scram.is_done() => {
            Err(DbError::new("28000", "the server skipped its part of SCRAM, so it may be a false one"))
        }
        _ => Ok(()),
    }
}

fn unsupported_auth(code: i32) -> DbError {
    let method = match code {
        3 => "a cleartext password",
        5 => "an MD5 password",
        _ => "an unknown kind of authentication",
    };
    let advice = "Coil supports scram-sha-256 and trust, so change the user's line in pg_hba.conf";
    DbError::new("28000", &format!("the server asks for {method}. {advice}"))
}

fn dial(config: &Config) -> Result<TcpStream, DbError> {
    let place = format!("{}:{}", config.host, config.port);
    let addresses = match (config.host.as_str(), config.port).to_socket_addrs() {
        Ok(addresses) => addresses,
        Err(error) => return Err(DbError::new("08001", &format!("can't look up the database's host {place}: {error}"))),
    };
    let mut reason = String::from("the host has no address");
    for address in addresses {
        match TcpStream::connect_timeout(&address, config.connect_timeout) {
            Ok(stream) => {
                // If this fails, small messages are only slower.
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Err(error) if is_timeout(&error) => reason = String::from("it did not answer in time"),
            Err(error) => reason = error.to_string(),
        }
    }
    Err(DbError::new("08001", &format!("can't connect to the database at {place}: {reason}")))
}
