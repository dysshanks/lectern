//! The single writer.
//!
//! One thread owns the only writable `Connection`. Callers submit a closure and await a
//! oneshot reply; the queue is bounded, so overload applies backpressure to the admin
//! path instead of growing memory (`S-8`). Migrations run here too, before the first job.

use std::path::PathBuf;
use std::time::Duration;

use rusqlite::Connection;
use tokio::sync::{mpsc, oneshot};

use crate::error::DbError;
use crate::schema;

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

type Job = Box<dyn FnOnce(&mut Connection) + Send + 'static>;

pub struct Writer {
    tx: mpsc::Sender<Job>,
}

impl Writer {
    pub fn spawn(path: PathBuf, queue: usize, _read_hint: usize) -> Result<Self, DbError> {
        let (tx, mut rx) = mpsc::channel::<Job>(queue);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), DbError>>();

        // One thread for the lifetime of the process, with a bounded queue. This is the
        // deliberate exception to L007: it is a bounded set of size one, not unbounded fan-out.
        // policy-allow: L007 reason="single writer thread, bounded queue, lifetime of process"
        let _writer = std::thread::spawn(move || {
            let mut conn = match open_write(&path) {
                Ok(mut conn) => match schema::apply(&mut conn) {
                    Ok(()) => {
                        let _ = ready_tx.send(Ok(()));
                        conn
                    }
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                        return;
                    }
                },
                Err(err) => {
                    let _ = ready_tx.send(Err(err));
                    return;
                }
            };

            while let Some(job) = rx.blocking_recv() {
                job(&mut conn);
            }

            // Shutdown: fold the WAL back into the main database file.
            let _ = conn
                .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
                .map(|_| ());
        });

        ready_rx
            .recv()
            .map_err(|_| DbError::Thread("writer exited before signalling readiness".into()))??;

        Ok(Self { tx })
    }

    pub async fn submit<F, T>(&self, work: F) -> Result<T, DbError>
    where
        F: FnOnce(&mut Connection) -> Result<T, DbError> + Send + 'static,
        T: Send + 'static,
    {
        let (reply, reply_rx) = oneshot::channel();
        let job: Job = Box::new(move |conn| {
            let _ = reply.send(work(conn));
        });
        self.tx.send(job).await.map_err(|_| DbError::WriterClosed)?;
        reply_rx.await.map_err(|_| DbError::WriterClosed)?
    }
}

fn open_write(path: &std::path::Path) -> Result<Connection, DbError> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    // WAL is set separately: it returns a row, so pragma_update would reject it.
    let _mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
    conn.execute_batch(
        "PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA temp_store = MEMORY;
         PRAGMA wal_autocheckpoint = 1000;",
    )?;
    Ok(conn)
}
