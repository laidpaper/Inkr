//! The answers given to sites that asked for permission.

use rusqlite::Connection;

use crate::Result;

/// Every saved answer: origin, kind (`inkr_core::PermissionKind::as_str`), allowed.
pub fn permission_all(conn: &Connection) -> Result<Vec<(String, String, bool)>> {
    Ok(conn
        .prepare("SELECT origin, kind, allowed FROM site_permissions ORDER BY origin, kind")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Saves the answer; `None` forgets it.
pub fn permission_set(
    conn: &Connection,
    origin: &str,
    kind: &str,
    allowed: Option<bool>,
) -> Result<()> {
    match allowed {
        Some(allowed) => conn.execute(
            "INSERT INTO site_permissions(origin, kind, allowed) VALUES (?1, ?2, ?3)
             ON CONFLICT(origin, kind) DO UPDATE SET allowed = excluded.allowed",
            (origin, kind, allowed),
        )?,
        None => conn.execute(
            "DELETE FROM site_permissions WHERE origin = ?1 AND kind = ?2",
            (origin, kind),
        )?,
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::test_db;

    #[test]
    fn answers_are_saved_replaced_and_forgotten() {
        let conn = test_db();
        permission_set(&conn, "https://a.test", "camera", Some(true)).expect("set");
        permission_set(&conn, "https://a.test", "camera", Some(false)).expect("replace");
        permission_set(&conn, "https://a.test", "location", Some(true)).expect("set");
        permission_set(&conn, "https://b.test", "camera", Some(true)).expect("set");
        permission_set(&conn, "https://b.test", "camera", None).expect("forget");
        let row = |o: &str, k: &str, a| (o.to_owned(), k.to_owned(), a);
        assert_eq!(
            permission_all(&conn).expect("list"),
            [
                row("https://a.test", "camera", false),
                row("https://a.test", "location", true)
            ]
        );
    }
}
