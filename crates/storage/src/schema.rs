//! The schema, and the migrations that build it. `PRAGMA user_version` says how many have run.

use rusqlite::Connection;

use crate::{Result, StorageError};

/// In order; entry `n` takes the database from version `n` to `n + 1`. Never edit one that has
/// shipped: add another.
const MIGRATIONS: &[&str] = &[
    // v1
    "
    CREATE TABLE history (
      id INTEGER PRIMARY KEY, url TEXT NOT NULL UNIQUE, title TEXT,
      visit_count INTEGER NOT NULL DEFAULT 0, last_visit INTEGER NOT NULL
    );
    CREATE TABLE visits (
      id INTEGER PRIMARY KEY, history_id INTEGER NOT NULL REFERENCES history(id) ON DELETE CASCADE,
      visited_at INTEGER NOT NULL, transition TEXT
    );
    CREATE INDEX visits_time ON visits(visited_at);
    CREATE INDEX visits_history ON visits(history_id);
    CREATE INDEX history_last_visit ON history(last_visit);
    CREATE TABLE bookmarks (
      id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES bookmarks(id) ON DELETE CASCADE,
      kind TEXT NOT NULL CHECK(kind IN ('folder','url')), title TEXT NOT NULL, url TEXT,
      position INTEGER NOT NULL, created_at INTEGER NOT NULL
    );
    CREATE INDEX bookmarks_parent ON bookmarks(parent_id, position);
    CREATE INDEX bookmarks_url ON bookmarks(url);
    CREATE TABLE site_settings (host TEXT PRIMARY KEY, zoom REAL, adblock_enabled INTEGER);
    CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    CREATE VIRTUAL TABLE history_fts USING fts5(url, title, content='history', content_rowid='id');
    CREATE TRIGGER history_ai AFTER INSERT ON history BEGIN
      INSERT INTO history_fts(rowid, url, title) VALUES (new.id, new.url, new.title);
    END;
    CREATE TRIGGER history_ad AFTER DELETE ON history BEGIN
      INSERT INTO history_fts(history_fts, rowid, url, title) VALUES ('delete', old.id, old.url, old.title);
    END;
    CREATE TRIGGER history_au AFTER UPDATE OF url, title ON history BEGIN
      INSERT INTO history_fts(history_fts, rowid, url, title) VALUES ('delete', old.id, old.url, old.title);
      INSERT INTO history_fts(rowid, url, title) VALUES (new.id, new.url, new.title);
    END;
    ",
    // v2
    "
    CREATE TABLE downloads (
      id INTEGER PRIMARY KEY, url TEXT NOT NULL, path TEXT NOT NULL, total_bytes INTEGER,
      received_bytes INTEGER NOT NULL DEFAULT 0, state TEXT NOT NULL, started_at INTEGER NOT NULL
    );
    CREATE INDEX downloads_time ON downloads(started_at);
    ",
    // v3
    "
    CREATE TABLE site_permissions (
      origin TEXT NOT NULL, kind TEXT NOT NULL, allowed INTEGER NOT NULL,
      PRIMARY KEY (origin, kind)
    );
    ",
];

/// The schema version this build produces.
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

/// Brings the database up to [`SCHEMA_VERSION`], each step in its own transaction. Refuses a
/// database written by a newer version rather than guess at its layout.
pub fn migrate(conn: &mut Connection) -> Result<()> {
    let found: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if found > SCHEMA_VERSION {
        return Err(StorageError::TooNew {
            found,
            known: SCHEMA_VERSION,
        });
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(found as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", index as i64 + 1)?;
        tx.commit()?;
        tracing::info!(version = index + 1, "database migrated");
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn test_db() -> Connection {
    let mut conn = Connection::open_in_memory().expect("memory db");
    conn.pragma_update(None, "foreign_keys", true).expect("fk");
    migrate(&mut conn).expect("migrate");
    conn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_database_gets_every_table() {
        let conn = test_db();
        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .expect("prepare")
            .query_map([], |row| row.get(0))
            .expect("query")
            .collect::<std::result::Result<_, _>>()
            .expect("rows");
        for table in [
            "bookmarks",
            "downloads",
            "history",
            "history_fts",
            "kv",
            "site_permissions",
            "site_settings",
            "visits",
        ] {
            assert!(
                tables.iter().any(|t| t == table),
                "{table} missing in {tables:?}"
            );
        }
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .expect("version");
        assert_eq!(version, SCHEMA_VERSION);
    }

    #[test]
    fn migrating_again_changes_nothing() {
        let mut conn = test_db();
        conn.execute("INSERT INTO kv VALUES ('a', 'b')", [])
            .expect("insert");
        migrate(&mut conn).expect("second run");
        let value: String = conn
            .query_row("SELECT value FROM kv WHERE key = 'a'", [], |r| r.get(0))
            .expect("row");
        assert_eq!(value, "b");
    }

    #[test]
    fn a_newer_database_is_refused() {
        let mut conn = Connection::open_in_memory().expect("memory db");
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .expect("set");
        assert!(matches!(
            migrate(&mut conn),
            Err(StorageError::TooNew { .. })
        ));
    }

    #[test]
    fn full_text_search_follows_the_history_table() {
        let conn = test_db();
        conn.execute(
            "INSERT INTO history(url, title, visit_count, last_visit) VALUES ('https://rust-lang.org/', 'Rust Language', 1, 1)",
            [],
        )
        .expect("insert");
        let hits = |q: &str| -> i64 {
            conn.query_row(
                "SELECT count(*) FROM history_fts WHERE history_fts MATCH ?1",
                [q],
                |r| r.get(0),
            )
            .expect("count")
        };
        assert_eq!(hits("rus*"), 1);
        conn.execute("UPDATE history SET title = 'Systems' WHERE id = 1", [])
            .expect("update");
        assert_eq!((hits("language"), hits("systems")), (0, 1));
        conn.execute("DELETE FROM history WHERE id = 1", [])
            .expect("delete");
        assert_eq!(hits("systems"), 0);
    }
}
