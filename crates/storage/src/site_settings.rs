use rusqlite::{Connection, OptionalExtension};

use crate::Result;

/// The zoom factor saved for `host`, if any.
pub fn site_zoom(conn: &Connection, host: &str) -> Result<Option<f64>> {
    Ok(conn
        .query_row(
            "SELECT zoom FROM site_settings WHERE host = ?1",
            [host],
            |r| r.get::<_, Option<f64>>(0),
        )
        .optional()?
        .flatten())
}

/// Every host that has a saved zoom, with it.
pub fn site_zoom_all(conn: &Connection) -> Result<Vec<(String, f64)>> {
    Ok(conn
        .prepare("SELECT host, zoom FROM site_settings WHERE zoom IS NOT NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Saves the zoom for `host`; `None` forgets it (back to the default).
pub fn set_site_zoom(conn: &Connection, host: &str, zoom: Option<f64>) -> Result<()> {
    conn.execute(
        "INSERT INTO site_settings(host, zoom) VALUES (?1, ?2)
         ON CONFLICT(host) DO UPDATE SET zoom = excluded.zoom",
        (host, zoom),
    )?;
    drop_empty_row(conn, host)
}

/// The hosts content blocking is switched off for.
pub fn adblock_disabled_hosts(conn: &Connection) -> Result<Vec<String>> {
    Ok(conn
        .prepare("SELECT host FROM site_settings WHERE adblock_enabled = 0 ORDER BY host")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Switches content blocking on (the default, which is not stored) or off for `host`.
pub fn set_adblock_enabled(conn: &Connection, host: &str, enabled: bool) -> Result<()> {
    conn.execute(
        "INSERT INTO site_settings(host, adblock_enabled) VALUES (?1, ?2)
         ON CONFLICT(host) DO UPDATE SET adblock_enabled = excluded.adblock_enabled",
        (host, (!enabled).then_some(false)),
    )?;
    drop_empty_row(conn, host)
}

/// A row with nothing set in it is just clutter.
fn drop_empty_row(conn: &Connection, host: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM site_settings WHERE host = ?1 AND zoom IS NULL AND adblock_enabled IS NULL",
        [host],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::test_db;

    #[test]
    fn zoom_is_saved_per_host_and_can_be_forgotten() {
        let conn = test_db();
        assert_eq!(site_zoom(&conn, "a.test").expect("get"), None);
        set_site_zoom(&conn, "a.test", Some(1.25)).expect("set");
        set_site_zoom(&conn, "b.test", Some(0.5)).expect("set");
        assert_eq!(site_zoom(&conn, "a.test").expect("get"), Some(1.25));
        set_site_zoom(&conn, "a.test", Some(1.5)).expect("replace");
        assert_eq!(site_zoom(&conn, "a.test").expect("get"), Some(1.5));
        set_site_zoom(&conn, "a.test", None).expect("forget");
        assert_eq!(site_zoom(&conn, "a.test").expect("get"), None);
        assert_eq!(site_zoom(&conn, "b.test").expect("get"), Some(0.5));
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM site_settings", [], |r| r.get(0))
            .expect("count");
        assert_eq!(rows, 1, "an empty row is removed");
    }

    #[test]
    fn all_saved_zooms_can_be_listed() {
        let conn = test_db();
        assert!(site_zoom_all(&conn).expect("list").is_empty());
        set_site_zoom(&conn, "a.test", Some(1.25)).expect("set");
        set_site_zoom(&conn, "b.test", Some(0.5)).expect("set");
        set_site_zoom(&conn, "c.test", Some(2.0)).expect("set");
        set_site_zoom(&conn, "c.test", None).expect("forget");
        let mut all = site_zoom_all(&conn).expect("list");
        all.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            all,
            [("a.test".to_owned(), 1.25), ("b.test".to_owned(), 0.5)]
        );
    }

    #[test]
    fn blocking_can_be_switched_off_per_host_and_on_again() {
        let conn = test_db();
        assert!(adblock_disabled_hosts(&conn).expect("list").is_empty());
        set_site_zoom(&conn, "b.test", Some(2.0)).expect("zoom");
        set_adblock_enabled(&conn, "b.test", false).expect("off");
        set_adblock_enabled(&conn, "a.test", false).expect("off");
        assert_eq!(
            adblock_disabled_hosts(&conn).expect("list"),
            ["a.test", "b.test"]
        );
        set_adblock_enabled(&conn, "a.test", true).expect("on");
        set_adblock_enabled(&conn, "b.test", true).expect("on");
        assert!(adblock_disabled_hosts(&conn).expect("list").is_empty());
        assert_eq!(site_zoom(&conn, "b.test").expect("zoom"), Some(2.0));
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM site_settings", [], |r| r.get(0))
            .expect("count");
        assert_eq!(rows, 1, "the row without any setting is removed");
    }

    #[test]
    fn forgetting_keeps_other_settings_of_the_host() {
        let conn = test_db();
        set_site_zoom(&conn, "a.test", Some(2.0)).expect("set");
        conn.execute(
            "UPDATE site_settings SET adblock_enabled = 0 WHERE host = 'a.test'",
            [],
        )
        .expect("update");
        set_site_zoom(&conn, "a.test", None).expect("forget");
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM site_settings", [], |r| r.get(0))
            .expect("count");
        assert_eq!(rows, 1);
    }
}
