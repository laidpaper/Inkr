//! Pages the user has visited: one row per address, plus one row per visit.

use rusqlite::{Connection, OptionalExtension};

use crate::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub id: i64,
    pub url: String,
    /// Empty when the page never had a title.
    pub title: String,
    pub visit_count: i64,
    /// Unix milliseconds.
    pub last_visit: i64,
}

#[derive(Debug, Clone, Default)]
pub struct HistoryFilter {
    /// Words that must all start a word of the address or title.
    pub text: Option<String>,
    /// Only entries last visited at or after this time (unix ms).
    pub from_ms: Option<i64>,
    /// ... and at or before this one.
    pub to_ms: Option<i64>,
}

/// An FTS5 query for `text`: every word must be the start of a word in the page's address or
/// title. `None` if the text has no words in it.
pub(crate) fn fts_query(text: &str) -> Option<String> {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| format!("\"{w}\"*"))
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

fn entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryEntry> {
    Ok(HistoryEntry {
        id: row.get(0)?,
        url: row.get(1)?,
        title: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
        visit_count: row.get(3)?,
        last_visit: row.get(4)?,
    })
}

/// Notes a visit to `url` at `at_ms`, creating its row if it is new. A missing or empty `title`
/// keeps the one already known. Returns the row's id.
pub fn record_visit(
    conn: &Connection,
    url: &str,
    title: Option<&str>,
    at_ms: i64,
    transition: &str,
) -> Result<i64> {
    let tx = conn.unchecked_transaction()?;
    let id: i64 = tx.query_row(
        "INSERT INTO history(url, title, visit_count, last_visit) VALUES (?1, ?2, 1, ?3)
         ON CONFLICT(url) DO UPDATE SET
           visit_count = visit_count + 1,
           last_visit = max(last_visit, excluded.last_visit),
           title = COALESCE(NULLIF(excluded.title, ''), title)
         RETURNING id",
        (url, title, at_ms),
        |row| row.get(0),
    )?;
    tx.execute(
        "INSERT INTO visits(history_id, visited_at, transition) VALUES (?1, ?2, ?3)",
        (id, at_ms, transition),
    )?;
    tx.commit()?;
    Ok(id)
}

/// Updates the title of an address that is already in the history. Returns whether anything
/// changed (an unknown address, or the same title, changes nothing).
pub fn set_title(conn: &Connection, url: &str, title: &str) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE history SET title = ?2 WHERE url = ?1 AND title IS NOT ?2",
        (url, title),
    )?;
    Ok(changed > 0)
}

/// Entries newest first, optionally narrowed by words and a time range.
pub fn history_list(
    conn: &Connection,
    filter: &HistoryFilter,
    limit: usize,
    offset: usize,
) -> Result<Vec<HistoryEntry>> {
    let (from, to) = (
        filter.from_ms.unwrap_or(i64::MIN),
        filter.to_ms.unwrap_or(i64::MAX),
    );
    let rows = match filter.text.as_deref().map(fts_query) {
        // Words were given, but none that can be searched for.
        Some(None) => return Ok(Vec::new()),
        Some(Some(query)) => conn
            .prepare(
                "SELECT h.id, h.url, h.title, h.visit_count, h.last_visit
                 FROM history_fts f JOIN history h ON h.id = f.rowid
                 WHERE history_fts MATCH ?1 AND h.last_visit BETWEEN ?2 AND ?3
                 ORDER BY h.last_visit DESC LIMIT ?4 OFFSET ?5",
            )?
            .query_map((query, from, to, limit as i64, offset as i64), entry)?
            .collect::<rusqlite::Result<Vec<_>>>()?,
        None => conn
            .prepare(
                "SELECT id, url, title, visit_count, last_visit FROM history
                 WHERE last_visit BETWEEN ?1 AND ?2
                 ORDER BY last_visit DESC LIMIT ?3 OFFSET ?4",
            )?
            .query_map((from, to, limit as i64, offset as i64), entry)?
            .collect::<rusqlite::Result<Vec<_>>>()?,
    };
    Ok(rows)
}

pub fn history_find(conn: &Connection, url: &str) -> Result<Option<HistoryEntry>> {
    Ok(conn
        .query_row(
            "SELECT id, url, title, visit_count, last_visit FROM history WHERE url = ?1",
            [url],
            entry,
        )
        .optional()?)
}

/// Removes one entry and its visits. Returns whether it existed.
pub fn history_delete(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.execute("DELETE FROM history WHERE id = ?1", [id])? > 0)
}

/// Removes the entry for an address (Shift+Delete on a suggestion). Returns whether it existed.
pub fn history_delete_url(conn: &Connection, url: &str) -> Result<bool> {
    Ok(conn.execute("DELETE FROM history WHERE url = ?1", [url])? > 0)
}

/// Forgets every visit between `from_ms` and `to_ms` (inclusive). An address with visits outside
/// the range stays, with its count and last visit worked out from what is left; one with none
/// left goes. Returns how many addresses went.
pub fn history_clear_range(conn: &Connection, from_ms: i64, to_ms: i64) -> Result<usize> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM visits WHERE visited_at BETWEEN ?1 AND ?2",
        (from_ms, to_ms),
    )?;
    tx.execute(
        "UPDATE history SET
           visit_count = (SELECT count(*) FROM visits WHERE history_id = history.id),
           last_visit = (SELECT max(visited_at) FROM visits WHERE history_id = history.id)
         WHERE EXISTS (SELECT 1 FROM visits WHERE history_id = history.id)",
        [],
    )?;
    let removed = tx.execute(
        "DELETE FROM history WHERE NOT EXISTS (SELECT 1 FROM visits WHERE history_id = history.id)",
        [],
    )?;
    tx.commit()?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::test_db;

    const DAY: i64 = 86_400_000;

    fn visit(conn: &Connection, url: &str, title: &str, at: i64) {
        record_visit(conn, url, Some(title), at, "link").expect("visit");
    }

    #[test]
    fn a_visit_creates_a_row_and_repeats_count_up() {
        let conn = test_db();
        let id = record_visit(&conn, "https://a.test/", Some("A"), 100, "typed").expect("visit");
        let again = record_visit(&conn, "https://a.test/", None, 300, "link").expect("visit");
        assert_eq!(id, again, "same address, same row");
        let e = history_find(&conn, "https://a.test/")
            .expect("find")
            .expect("row");
        assert_eq!(
            (e.visit_count, e.last_visit, e.title.as_str()),
            (2, 300, "A"),
            "an unknown title keeps the old one"
        );
        // An older visit recorded late does not move the last visit back.
        record_visit(&conn, "https://a.test/", Some(""), 200, "link").expect("visit");
        let e = history_find(&conn, "https://a.test/")
            .expect("find")
            .expect("row");
        assert_eq!(
            (e.visit_count, e.last_visit, e.title.as_str()),
            (3, 300, "A")
        );
        let visits: i64 = conn
            .query_row("SELECT count(*) FROM visits", [], |r| r.get(0))
            .expect("count");
        assert_eq!(visits, 3);
    }

    #[test]
    fn titles_update_only_for_known_addresses_and_only_when_different() {
        let conn = test_db();
        assert!(!set_title(&conn, "https://nope.test/", "x").expect("set"));
        visit(&conn, "https://a.test/", "Old", 1);
        assert!(set_title(&conn, "https://a.test/", "New").expect("set"));
        assert!(!set_title(&conn, "https://a.test/", "New").expect("same"));
        let e = history_find(&conn, "https://a.test/")
            .expect("find")
            .expect("row");
        assert_eq!(e.title, "New");
        // A page that never had a title shows an empty one.
        record_visit(&conn, "https://b.test/", None, 2, "link").expect("visit");
        let e = history_find(&conn, "https://b.test/")
            .expect("find")
            .expect("row");
        assert_eq!(e.title, "");
    }

    #[test]
    fn the_list_is_newest_first_and_pages() {
        let conn = test_db();
        for i in 0..5 {
            visit(
                &conn,
                &format!("https://{i}.test/"),
                &format!("Page {i}"),
                i * 10,
            );
        }
        let all = history_list(&conn, &HistoryFilter::default(), 10, 0).expect("list");
        let urls: Vec<_> = all.iter().map(|e| e.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://4.test/",
                "https://3.test/",
                "https://2.test/",
                "https://1.test/",
                "https://0.test/"
            ]
        );
        let page = history_list(&conn, &HistoryFilter::default(), 2, 2).expect("page");
        assert_eq!(page.len(), 2);
        assert_eq!(page[0].url, "https://2.test/");
    }

    #[test]
    fn the_list_can_be_limited_to_a_time_range() {
        let conn = test_db();
        visit(&conn, "https://old.test/", "Old", DAY);
        visit(&conn, "https://mid.test/", "Mid", 5 * DAY);
        visit(&conn, "https://new.test/", "New", 9 * DAY);
        let filter = HistoryFilter {
            from_ms: Some(2 * DAY),
            to_ms: Some(6 * DAY),
            ..Default::default()
        };
        let got = history_list(&conn, &filter, 10, 0).expect("list");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].url, "https://mid.test/");
    }

    #[test]
    fn search_finds_pages_by_title_word_or_address_part() {
        let conn = test_db();
        visit(
            &conn,
            "https://www.rust-lang.org/",
            "Rust Programming Language",
            1,
        );
        visit(
            &conn,
            "https://example.com/pasta",
            "A recipe for carbonara",
            2,
        );
        let find = |text: &str| -> Vec<String> {
            let filter = HistoryFilter {
                text: Some(text.to_owned()),
                ..Default::default()
            };
            history_list(&conn, &filter, 10, 0)
                .expect("list")
                .into_iter()
                .map(|e| e.url)
                .collect()
        };
        assert_eq!(find("carbonara"), ["https://example.com/pasta"]);
        assert_eq!(
            find("CARBON"),
            ["https://example.com/pasta"],
            "prefix, any case"
        );
        assert_eq!(find("programming language"), ["https://www.rust-lang.org/"]);
        assert_eq!(
            find("lang"),
            ["https://www.rust-lang.org/"],
            "part of the address"
        );
        assert!(find("carbonara rust").is_empty(), "all words must match");
        assert!(find("zzz").is_empty());
        assert!(find("   ").is_empty(), "nothing to search for");
        assert!(find("\"*()").is_empty(), "punctuation is not a query");
    }

    #[test]
    fn an_entry_can_be_deleted_by_its_address() {
        let conn = test_db();
        visit(&conn, "https://a.test/", "Alpha", 1);
        assert!(history_delete_url(&conn, "https://a.test/").expect("delete"));
        assert!(!history_delete_url(&conn, "https://a.test/").expect("again"));
        assert!(history_find(&conn, "https://a.test/")
            .expect("find")
            .is_none());
    }

    #[test]
    fn deleting_an_entry_removes_its_visits_and_its_search_entry() {
        let conn = test_db();
        visit(&conn, "https://a.test/", "Alpha", 1);
        visit(&conn, "https://a.test/", "Alpha", 2);
        let id = history_find(&conn, "https://a.test/")
            .expect("find")
            .expect("row")
            .id;
        assert!(history_delete(&conn, id).expect("delete"));
        assert!(!history_delete(&conn, id).expect("again"));
        let visits: i64 = conn
            .query_row("SELECT count(*) FROM visits", [], |r| r.get(0))
            .expect("count");
        assert_eq!(visits, 0);
        let filter = HistoryFilter {
            text: Some("alpha".into()),
            ..Default::default()
        };
        assert!(history_list(&conn, &filter, 10, 0)
            .expect("list")
            .is_empty());
    }

    #[test]
    fn clearing_a_range_keeps_what_was_visited_outside_it() {
        let conn = test_db();
        visit(&conn, "https://only-old.test/", "Old", DAY);
        visit(&conn, "https://both.test/", "Both", DAY);
        visit(&conn, "https://both.test/", "Both", 5 * DAY);
        visit(&conn, "https://both.test/", "Both", 5 * DAY + 1);
        visit(&conn, "https://only-new.test/", "New", 5 * DAY);

        // Forget day 4..6.
        let removed = history_clear_range(&conn, 4 * DAY, 6 * DAY).expect("clear");
        assert_eq!(removed, 1, "only-new had nothing left");
        assert!(history_find(&conn, "https://only-new.test/")
            .expect("find")
            .is_none());
        let both = history_find(&conn, "https://both.test/")
            .expect("find")
            .expect("kept");
        assert_eq!((both.visit_count, both.last_visit), (1, DAY));
        assert!(history_find(&conn, "https://only-old.test/")
            .expect("find")
            .is_some());

        // Everything.
        history_clear_range(&conn, i64::MIN, i64::MAX).expect("clear all");
        assert!(history_list(&conn, &HistoryFilter::default(), 10, 0)
            .expect("list")
            .is_empty());
    }

    #[test]
    fn query_words_are_made_safe() {
        assert_eq!(
            fts_query("rust lang").as_deref(),
            Some("\"rust\"* \"lang\"*")
        );
        assert_eq!(fts_query("a-b").as_deref(), Some("\"a\"* \"b\"*"));
        assert_eq!(fts_query("\"; DROP").as_deref(), Some("\"DROP\"*"));
        assert_eq!(fts_query(" ***"), None);
        assert_eq!(fts_query("наука").as_deref(), Some("\"наука\"*"));
    }
}
