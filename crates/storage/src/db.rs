//! The database on its own thread. Jobs go in over a channel and run one at a time; a reply comes
//! back for those that want one, so the UI can `await` a result without ever touching SQLite.

use std::{
    future::Future,
    path::{Path, PathBuf},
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

enum Source {
    File(PathBuf),
    Memory,
}

fn configure(conn: &mut Connection) -> Result<()> {
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    schema::migrate(conn)
}

fn open_file(path: &Path) -> Result<Connection> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut conn = Connection::open(path)?;
    // WAL keeps readers and the writer out of each other's way and makes small commits cheap.
    conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    configure(&mut conn)?;
    Ok(conn)
}

fn open_memory() -> Option<Connection> {
    let mut conn = Connection::open_in_memory().ok()?;
    configure(&mut conn).ok()?;
    Some(conn)
}

/// Moves a database that cannot be used out of the way, with its journal files.
fn move_aside(path: &Path) {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".corrupt-{stamp}"));
    match std::fs::rename(path, path.with_file_name(name)) {
        Ok(()) => tracing::warn!(path = %path.display(), "moved an unreadable database aside"),
        Err(e) => tracing::error!(error = %e, "could not move the unreadable database aside"),
    }
    for suffix in ["-wal", "-shm"] {
        let mut journal = path.as_os_str().to_owned();
        journal.push(suffix);
        let _ = std::fs::remove_file(journal);
    }
}

fn open_connection(source: &Source) -> Option<Connection> {
    let Source::File(path) = source else {
        return open_memory();
    };
    match open_file(path) {
        Ok(conn) => Some(conn),
        Err(e @ StorageError::TooNew { .. }) => {
            tracing::warn!(error = %e, "using a database in memory for this run");
            open_memory()
        }
        Err(e) => {
            tracing::warn!(error = %e, "the database could not be opened; starting a new one");
            move_aside(path);
            open_file(path)
                .map_err(|e| tracing::error!(error = %e, "a new database could not be made either"))
                .ok()
                .or_else(open_memory)
        }
    }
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
    /// Starts the database thread for the file at `path`. Nothing waits for the disk: the thread
    /// opens (creating if need be), migrates and then serves jobs, which queue up until it is
    /// ready. A file that cannot be read is moved aside (`inkr.db.corrupt-<time>`) and replaced;
    /// one written by a newer version is left alone and this run uses a database in memory.
    pub fn open(path: &Path) -> Self {
        Self::spawn(Source::File(path.to_owned()))
    }

    /// A database that lives only as long as the program (tests).
    pub fn open_in_memory() -> Self {
        Self::spawn(Source::Memory)
    }

    fn spawn(source: Source) -> Self {
        let (sender, receiver) = mpsc::channel::<Message>();
        let thread = std::thread::Builder::new()
            .name("storage".into())
            .spawn(move || {
                let Some(mut conn) = open_connection(&source) else {
                    return;
                };
                while let Ok(Message::Job(job)) = receiver.recv() {
                    job(&mut conn);
                }
                tracing::debug!("storage thread ends");
            })
            .map_err(|e| tracing::error!(error = %e, "could not start the storage thread"))
            .ok();
        Self {
            inner: Arc::new(Inner {
                sender,
                thread: Mutex::new(thread),
            }),
        }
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
        let storage = Storage::open_in_memory();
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
        let storage = Storage::open_in_memory();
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
        let storage = Storage::open_in_memory();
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
            let storage = Storage::open(&path);
            storage.run(|conn| kv_set(conn, "session", "{\"tabs\":3}"));
            storage.run(|conn| {
                record_visit(conn, "https://a.test/", Some("A"), 1, "link").map(|_| ())
            });
            // Dropping the last handle waits for the queue to finish.
        }
        let storage = Storage::open(&path);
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
        let storage = Storage::open_in_memory();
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
    fn a_file_that_is_not_a_database_is_moved_aside_and_replaced() {
        let path = temp_file("garbage");
        let dir = path.parent().expect("dir").to_owned();
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(&path, b"this is not an sqlite file at all, just some text").expect("write");
        let storage = Storage::open(&path);
        storage.run(|conn| kv_set(conn, "k", "v"));
        assert_eq!(
            storage
                .call_blocking(|conn| kv_get(conn, "k"))
                .expect("get")
                .as_deref(),
            Some("v"),
            "a fresh database works"
        );
        drop(storage);
        let moved: Vec<_> = std::fs::read_dir(&dir)
            .expect("dir")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt-"))
            .collect();
        assert_eq!(moved.len(), 1, "the broken file is kept for a look");
        // And what was written to the new file is there on the next start.
        let storage = Storage::open(&path);
        assert_eq!(
            storage
                .call_blocking(|conn| kv_get(conn, "k"))
                .expect("get")
                .as_deref(),
            Some("v")
        );
        drop(storage);
        let _ = std::fs::remove_dir_all(dir.parent().expect("root"));
    }

    #[test]
    fn a_database_from_a_newer_version_is_left_untouched() {
        let path = temp_file("newer");
        let dir = path.parent().expect("dir").to_owned();
        std::fs::create_dir_all(&dir).expect("mkdir");
        {
            let conn = Connection::open(&path).expect("create");
            conn.pragma_update(None, "user_version", crate::schema::SCHEMA_VERSION + 5)
                .expect("version");
            conn.execute("CREATE TABLE future (x)", []).expect("table");
        }
        let storage = Storage::open(&path);
        // This run works (in memory) ...
        storage.run(|conn| kv_set(conn, "k", "v"));
        assert_eq!(
            storage
                .call_blocking(|conn| kv_get(conn, "k"))
                .expect("get")
                .as_deref(),
            Some("v")
        );
        drop(storage);
        // ... and the file is exactly as it was: not renamed, not migrated.
        let conn = Connection::open(&path).expect("reopen");
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .expect("version");
        assert_eq!(version, crate::schema::SCHEMA_VERSION + 5);
        let others = std::fs::read_dir(&dir).expect("dir").count();
        assert!(others <= 3, "no corrupt copy was made ({others} entries)");
        drop(conn);
        let _ = std::fs::remove_dir_all(dir.parent().expect("root"));
    }
}
