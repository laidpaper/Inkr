//! The list of downloads.

use rusqlite::{Connection, Row};

use crate::Result;

/// One download, as kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadRecord {
    pub key: i64,
    pub url: String,
    pub path: String,
    pub total: Option<i64>,
    pub received: i64,
    /// `inkr_core::DownloadState::as_str`.
    pub state: String,
    /// Unix ms.
    pub started_at: i64,
}

fn record(row: &Row) -> rusqlite::Result<DownloadRecord> {
    Ok(DownloadRecord {
        key: row.get(0)?,
        url: row.get(1)?,
        path: row.get(2)?,
        total: row.get(3)?,
        received: row.get(4)?,
        state: row.get(5)?,
        started_at: row.get(6)?,
    })
}

/// Adds the download, or replaces what was kept under its key.
pub fn download_save(conn: &Connection, d: &DownloadRecord) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO downloads(id, url, path, total_bytes, received_bytes, state, started_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        (d.key, &d.url, &d.path, d.total, d.received, &d.state, d.started_at),
    )?;
    Ok(())
}

/// Newest first.
pub fn download_list(conn: &Connection, limit: usize) -> Result<Vec<DownloadRecord>> {
    Ok(conn
        .prepare(
            "SELECT id, url, path, total_bytes, received_bytes, state, started_at FROM downloads
             ORDER BY started_at DESC, id DESC LIMIT ?1",
        )?
        .query_map([limit as i64], record)?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn download_delete(conn: &Connection, key: i64) -> Result<()> {
    conn.execute("DELETE FROM downloads WHERE id = ?1", [key])?;
    Ok(())
}

/// Forgets the downloads started in the range (unix ms, inclusive) that are not still going.
pub fn download_clear_range(conn: &Connection, from: i64, to: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM downloads WHERE started_at BETWEEN ?1 AND ?2
         AND state NOT IN ('running', 'paused')",
        (from, to),
    )?;
    Ok(())
}

/// Whatever was still going when the browser last ended did not finish.
pub fn download_mark_abandoned(conn: &Connection) -> Result<usize> {
    Ok(conn.execute(
        "UPDATE downloads SET state = 'interrupted' WHERE state IN ('running', 'paused')",
        [],
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::test_db;

    fn d(key: i64, state: &str) -> DownloadRecord {
        DownloadRecord {
            key,
            url: format!("https://a.test/{key}"),
            path: format!("C:/dl/{key}"),
            total: Some(10),
            received: 3,
            state: state.to_owned(),
            started_at: key * 100,
        }
    }

    #[test]
    fn saved_listed_replaced_and_deleted() {
        let conn = test_db();
        download_save(&conn, &d(1, "running")).expect("save");
        download_save(&conn, &d(2, "completed")).expect("save");
        let mut done = d(1, "completed");
        done.total = None;
        download_save(&conn, &done).expect("replace");
        let list = download_list(&conn, 10).expect("list");
        assert_eq!(list, [d(2, "completed"), done]);
        assert_eq!(download_list(&conn, 1).expect("list").len(), 1);
        download_delete(&conn, 2).expect("delete");
        assert_eq!(download_list(&conn, 10).expect("list").len(), 1);
    }

    #[test]
    fn clearing_keeps_what_is_still_going() {
        let conn = test_db();
        for (key, state) in [
            (1, "completed"),
            (2, "running"),
            (3, "cancelled"),
            (4, "paused"),
        ] {
            download_save(&conn, &d(key, state)).expect("save");
        }
        download_clear_range(&conn, 0, 350).expect("clear");
        let keys: Vec<i64> = download_list(&conn, 10)
            .expect("list")
            .iter()
            .map(|d| d.key)
            .collect();
        assert_eq!(keys, [4, 2]);
    }

    #[test]
    fn what_did_not_finish_is_marked() {
        let conn = test_db();
        download_save(&conn, &d(1, "running")).expect("save");
        download_save(&conn, &d(2, "paused")).expect("save");
        download_save(&conn, &d(3, "completed")).expect("save");
        assert_eq!(download_mark_abandoned(&conn).expect("mark"), 2);
        let states: Vec<String> = download_list(&conn, 10)
            .expect("list")
            .into_iter()
            .map(|d| d.state)
            .collect();
        assert_eq!(states, ["completed", "interrupted", "interrupted"]);
    }
}
