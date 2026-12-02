//! The database on its own thread. Jobs go in over a channel and run one at a time; a reply comes
//! back for those that want one, so the UI can `await` a result without ever touching SQLite.

use std::{
    future::Future,
    path::Path,
    pin::Pin,
    sync::{
        mpsc::{self, Sender},
        Arc, Mutex,
    },
    task::{Context, Poll},
    thread::JoinHandle,
};

use futures::channel::oneshot;
use rusqlite::Connection;

use crate::{schema, Result, StorageError};

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

enum Message {
    Job(Job),
    Shutdown,
}

struct Inner {
    sender: Sender<Message>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Everything queued before this still runs: jobs are handled in order.
        let _ = self.sender.send(Message::Shutdown);
        if let Some(thread) = self.thread.lock().ok().and_then(|mut t| t.take()) {
            let _ = thread.join();
        }
    }
}

/// A handle to the database thread. Cheap to clone; the thread ends, after finishing what was
/// queued, when the last clone is dropped.
#[derive(Clone)]
pub struct Storage {
    inner: Arc<Inner>,
}

/// The answer to a job, as a future. The job is already queued when this is returned.
pub struct Reply<T>(oneshot::Receiver<Result<T>>);

impl<T> Future for Reply<T> {
    type Output = Result<T>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match Pin::new(&mut self.0).poll(cx) {
            Poll::Ready(Ok(result)) => Poll::Ready(result),
            // The thread went away without answering.
            Poll::Ready(Err(_)) => Poll::Ready(Err(StorageError::Closed)),
            Poll::Pending => Poll::Pending,
        }
    }
}

impl Storage {
    /// Opens (creating if need be) the database file at `path` and brings it up to date.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let conn = Connection::open(path)?;
        // WAL keeps readers and the writer out of each other's way and makes small commits cheap.
        conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::start(conn)
    }

    /// A database that lives only as long as the program (tests, and the fallback when the file
    /// cannot be opened).
    pub fn open_in_memory() -> Result<Self> {
        Self::start(Connection::open_in_memory()?)
    }

    fn start(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        schema::migrate(&mut conn)?;

        let (sender, receiver) = mpsc::channel::<Message>();
        let thread = std::thread::Builder::new()
            .name("storage".into())
            .spawn(move || {
                while let Ok(Message::Job(job)) = receiver.recv() {
                    job(&mut conn);
                }
                tracing::debug!("storage thread ends");
            })?;
        Ok(Self {
            inner: Arc::new(Inner {
                sender,
                thread: Mutex::new(Some(thread)),
            }),
        })
    }

    /// Queues `job` and returns its result as a future.
    pub fn call<T, F>(&self, job: F) -> Reply<T>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T> + Send + 'static,
    {
        let (reply, receiver) = oneshot::channel();
        let message = Message::Job(Box::new(move |conn| {
            // The asker may have stopped waiting; that is fine.
            let _ = reply.send(job(conn));
        }));
        // If the thread is gone the sender is dropped with the message and the reply says so.
        let _ = self.inner.sender.send(message);
        Reply(receiver)
    }

    /// Queues `job` and does not wait for it; a failure is logged.
    pub fn run<F>(&self, job: F)
    where
        F: FnOnce(&Connection) -> Result<()> + Send + 'static,
    {
        let message = Message::Job(Box::new(move |conn| {
            if let Err(e) = job(conn) {
                tracing::warn!(error = %e, "a database job failed");
            }
        }));
        let _ = self.inner.sender.send(message);
    }

    /// Queues `job` and waits for its result. For tests and for shutdown, never for the UI.
    pub fn call_blocking<T, F>(&self, job: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T> + Send + 'static,
    {
        futures::executor::block_on(self.call(job))
    }

    /// Waits until everything queued so far has run.
    pub fn flush(&self) {
        let _ = self.call_blocking(|_| Ok(()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queries::*;

    fn temp_file(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("inkr-storage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("nested").join("inkr.db")
    }

    #[test]
    fn jobs_run_in_order_on_another_thread_and_answer() {
        let storage = Storage::open_in_memory().expect("open");
        let caller = std::thread::current().id();
        let worker = storage
            .call_blocking(|_| Ok(std::thread::current().id()))
            .expect("call");
        assert_ne!(caller, worker);

        for i in 0..50 {
            storage.run(move |conn| kv_set(conn, "n", &i.to_string()));
        }
        let last = storage
            .call_blocking(|conn| kv_get(conn, "n"))
            .expect("get");
        assert_eq!(last.as_deref(), Some("49"), "queued jobs ran in order");
    }

    #[test]
    fn a_reply_can_be_awaited_without_blocking_the_asker() {
        let storage = Storage::open_in_memory().expect("open");
        let reply = storage.call(|conn| {
            kv_set(conn, "a", "b")?;
            kv_get(conn, "a")
        });
        // Not awaited yet, but the job is already queued: a second one sees its effect.
        let seen = storage
            .call_blocking(|conn| kv_get(conn, "a"))
            .expect("get");
        assert_eq!(seen.as_deref(), Some("b"));
        assert_eq!(
            futures::executor::block_on(reply)
                .expect("reply")
                .as_deref(),
            Some("b")
        );
    }

    #[test]
    fn an_error_in_a_job_comes_back_and_the_thread_carries_on() {
        let storage = Storage::open_in_memory().expect("open");
        let bad = storage.call_blocking(|conn| {
            conn.execute("INSERT INTO nope VALUES (1)", [])?;
            Ok(())
        });
        assert!(matches!(bad, Err(StorageError::Sqlite(_))));
        storage.run(|_| Err(StorageError::Invalid("logged, not fatal")));
        assert_eq!(
            storage
                .call_blocking(|conn| kv_get(conn, "x"))
                .expect("get"),
            None
        );
    }

    #[test]
    fn data_survives_closing_and_reopening_the_file() {
        let path = temp_file("reopen");
        {
            let storage = Storage::open(&path).expect("open");
            storage.run(|conn| kv_set(conn, "session", "{\"tabs\":3}"));
            storage.run(|conn| {
                record_visit(conn, "https://a.test/", Some("A"), 1, "link").map(|_| ())
            });
            // Dropping the last handle waits for the queue to finish.
        }
        let storage = Storage::open(&path).expect("reopen");
        let session = storage
            .call_blocking(|conn| kv_get(conn, "session"))
            .expect("get");
        assert_eq!(session.as_deref(), Some("{\"tabs\":3}"));
        let page = storage
            .call_blocking(|conn| history_find(conn, "https://a.test/"))
            .expect("find");
        assert_eq!(page.map(|p| p.title), Some("A".to_owned()));
        drop(storage);
        let _ = std::fs::remove_dir_all(path.parent().and_then(Path::parent).expect("dir"));
    }

    #[test]
    fn clones_share_one_thread_which_ends_with_the_last() {
        let storage = Storage::open_in_memory().expect("open");
        let other = storage.clone();
        storage.run(|conn| kv_set(conn, "k", "v"));
        drop(storage);
        assert_eq!(
            other
                .call_blocking(|conn| kv_get(conn, "k"))
                .expect("get")
                .as_deref(),
            Some("v")
        );
    }

    #[test]
    fn a_file_that_is_not_a_database_is_an_error_not_a_panic() {
        let path = temp_file("garbage");
        std::fs::create_dir_all(path.parent().expect("dir")).expect("mkdir");
        std::fs::write(&path, b"this is not an sqlite file at all, just some text").expect("write");
        assert!(Storage::open(&path).is_err());
        let _ = std::fs::remove_dir_all(path.parent().and_then(Path::parent).expect("dir"));
    }
}
