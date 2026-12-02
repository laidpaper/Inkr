use rusqlite::{Connection, OptionalExtension};

use crate::Result;

pub fn kv_get(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM kv WHERE key = ?1", [key], |r| r.get(0))
        .optional()?)
}

pub fn kv_set(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO kv(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        (key, value),
    )?;
    Ok(())
}

pub fn kv_delete(conn: &Connection, key: &str) -> Result<()> {
    conn.execute("DELETE FROM kv WHERE key = ?1", [key])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::test_db;

    #[test]
    fn set_get_replace_delete() {
        let conn = test_db();
        assert_eq!(kv_get(&conn, "k").expect("get"), None);
        kv_set(&conn, "k", "one").expect("set");
        kv_set(&conn, "k", "two").expect("replace");
        assert_eq!(kv_get(&conn, "k").expect("get").as_deref(), Some("two"));
        kv_delete(&conn, "k").expect("delete");
        assert_eq!(kv_get(&conn, "k").expect("get"), None);
        kv_delete(&conn, "k").expect("deleting nothing is fine");
    }
}
