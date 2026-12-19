use crate::db::Db;
use crate::error::DbError;
use crate::url;
use std::fmt;
use std::mem;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Connections that threads share. A clone is the same pool.
///
/// A connection is opened when one is first needed, so a bad URL or an absent server gives its error in `get`.
#[derive(Clone)]
pub struct Pool {
    shared: Arc<Shared>,
    wait: Duration,
}

struct Shared {
    url: String,
    size: usize,
    state: Mutex<State>,
    /// Told when a connection is returned or closed.
    changed: Condvar,
}

struct State {
    idle: Vec<Db>,
    /// How many are idle, lent or being opened.
    open: usize,
}

/// What a caller of `get` may do next.
enum Turn {
    Reuse(Db),
    Open,
}

impl Pool {
    /// A pool of up to `size` connections, and of at least one. `get` waits up to 5 seconds for a free one.
    pub fn new(url: &str, size: usize) -> Pool {
        let shared = Shared {
            url: String::from(url),
            size: if size == 0 { 1 } else { size },
            state: Mutex::new(State { idle: Vec::new(), open: 0 }),
            changed: Condvar::new(),
        };
        Pool { shared: Arc::new(shared), wait: Duration::from_secs(5) }
    }

    pub fn with_wait(mut self, wait: Duration) -> Pool {
        self.wait = wait;
        self
    }

    /// Lends a connection until the guard is dropped.
    ///
    /// Take one per request. A thread that holds one and asks for another may be waiting for itself.
    pub fn get(&self) -> Result<PoolGuard, DbError> {
        let deadline = Instant::now().checked_add(self.wait);
        loop {
            match self.shared.take_turn(deadline)? {
                Turn::Open => return self.open(),
                Turn::Reuse(db) => {
                    if db.is_quiet() {
                        return Ok(PoolGuard { db, shared: Arc::clone(&self.shared) });
                    }
                    // The server closed it meanwhile.
                    drop(db);
                    self.shared.forget_one();
                }
            }
        }
    }

    fn open(&self) -> Result<PoolGuard, DbError> {
        let opened = match url::parse(&self.shared.url) {
            Ok(config) => Db::open(&config),
            Err(error) => Err(error),
        };
        match opened {
            Ok(db) => Ok(PoolGuard { db, shared: Arc::clone(&self.shared) }),
            Err(error) => {
                self.shared.forget_one();
                Err(error)
            }
        }
    }
}

impl Shared {
    /// A poisoned lock is fine, since nothing under it can stop halfway.
    fn lock(&self) -> MutexGuard<'_, State> {
        match self.state.lock() {
            Ok(state) => state,
            Err(poison) => poison.into_inner(),
        }
    }

    fn take_turn(&self, deadline: Option<Instant>) -> Result<Turn, DbError> {
        let mut state = self.lock();
        loop {
            if let Some(db) = state.idle.pop() {
                return Ok(Turn::Reuse(db));
            }
            if state.open < self.size {
                state.open = state.open.saturating_add(1);
                return Ok(Turn::Open);
            }
            let left = match deadline {
                Some(deadline) => deadline.saturating_duration_since(Instant::now()),
                None => Duration::from_secs(3600),
            };
            if left.is_zero() {
                let message = format!("all {} database connections are in use, and none came free in time", self.size);
                return Err(DbError::new("53300", &message));
            }
            state = match self.changed.wait_timeout(state, left) {
                Ok((state, _)) => state,
                Err(poison) => poison.into_inner().0,
            };
        }
    }

    /// A connection was closed, so another may be opened.
    fn forget_one(&self) {
        let mut state = self.lock();
        state.open = state.open.saturating_sub(1);
        drop(state);
        self.changed.notify_one();
    }

    fn give_back(&self, mut db: Db) {
        let is_clean = db.rollback().is_ok() && !db.in_transaction();
        if !is_clean || db.is_closed() {
            drop(db);
            self.forget_one();
            return;
        }
        let mut state = self.lock();
        state.idle.push(db);
        drop(state);
        self.changed.notify_one();
    }
}

/// A connection on loan. It goes back when this is dropped, after a rollback if a transaction is open.
///
/// The session's other state stays, so undo a `set`, an advisory lock or a new timeout yourself.
pub struct PoolGuard {
    db: Db,
    shared: Arc<Shared>,
}

impl Deref for PoolGuard {
    type Target = Db;

    fn deref(&self) -> &Db {
        &self.db
    }
}

impl DerefMut for PoolGuard {
    fn deref_mut(&mut self) -> &mut Db {
        &mut self.db
    }
}

impl Drop for PoolGuard {
    fn drop(&mut self) {
        let db = mem::replace(&mut self.db, Db::closed());
        self.shared.give_back(db);
    }
}

impl fmt::Debug for PoolGuard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PoolGuard")
    }
}

impl fmt::Debug for Pool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Pool")
    }
}
