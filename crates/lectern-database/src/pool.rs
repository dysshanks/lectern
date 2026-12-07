//! Bounded pool of read-only connections.
//!
//! A permit is taken before the blocking work is scheduled, so the number of concurrent
//! queries is bounded by construction rather than by hope. Connections are reused; a
//! failed query still returns its connection.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use tokio::sync::Semaphore;

use crate::error::DbError;

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

pub fn open_read(path: &Path) -> Result<Connection, DbError> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA query_only = ON;",
    )?;
    Ok(conn)
}

pub struct ReadPool {
    path: PathBuf,
    idle: Mutex<Vec<Connection>>,
    permits: Arc<Semaphore>,
    max_idle: usize,
}

impl ReadPool {
    pub fn new(path: PathBuf, size: usize) -> Result<Arc<Self>, DbError> {
        // Fail fast: a pool that cannot open a single connection is a startup error.
        let first = open_read(&path)?;
        let pool = Arc::new(Self {
            path,
            idle: Mutex::new(vec![first]),
            permits: Arc::new(Semaphore::new(size)),
            max_idle: size,
        });
        Ok(pool)
    }

    fn checkout(&self) -> Result<Connection, DbError> {
        if let Some(conn) = self.idle.lock().map_err(|_| DbError::Poisoned)?.pop() {
            return Ok(conn);
        }
        open_read(&self.path)
    }

    fn checkin(&self, conn: Connection) {
        if let Ok(mut idle) = self.idle.lock() {
            if idle.len() < self.max_idle {
                idle.push(conn);
            }
        }
    }

    /// Runs `work` on a blocking thread with a pooled connection.
    pub async fn read<T, F>(self: &Arc<Self>, work: F) -> Result<T, DbError>
    where
        F: FnOnce(&Connection) -> Result<T, DbError> + Send + 'static,
        T: Send + 'static,
    {
        let permit = Arc::clone(&self.permits)
            .acquire_owned()
            .await
            .map_err(|_| DbError::PoolClosed)?;
        let pool = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let conn = pool.checkout()?;
            let result = work(&conn);
            pool.checkin(conn);
            result
        })
        .await
        .map_err(|e| DbError::Join(e.to_string()))?
    }

    pub fn capacity(&self) -> usize {
        self.permits.available_permits() + self.idle.lock().map(|g| g.len()).unwrap_or(0)
    }
}
