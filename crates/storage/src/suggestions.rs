//! Address bar suggestions: pages from the history and the bookmarks that match what was typed,
//! those whose host starts with it first, then by how often and how recently they were visited.

use std::collections::HashMap;

use rusqlite::Connection;

use crate::{history::fts_query, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionKind {
    History,
    Bookmark,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub url: String,
    pub title: String,
    pub kind: SuggestionKind,
    pub score: f64,
}

const DAY_MS: i64 = 86_400_000;
/// Added when the host starts with what was typed: such a page beats any amount of frecency.
const HOST_PREFIX_BONUS: f64 = 10_000.0;
/// Added for a page that is bookmarked.
const BOOKMARK_BONUS: f64 = 150.0;

/// How much a page is worth suggesting: visits count for more the more recent they are
/// (full weight within four days, fading to a tenth after three months), and many visits help
/// with diminishing returns.
pub fn frecency(visit_count: i64, last_visit_ms: i64, now_ms: i64) -> f64 {
    let age_days = (now_ms - last_visit_ms).max(0) / DAY_MS;
    let recency = match age_days {
        0..=4 => 100.0,
        5..=14 => 70.0,
        15..=31 => 50.0,
        32..=90 => 30.0,
        _ => 10.0,
    };
    recency * (1.0 + (visit_count.max(1) as f64).ln())
}

/// `text` with the characters LIKE treats specially made literal (use with `ESCAPE '\'`).
fn like_escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Whether the host of `url` (without `www.`) starts with `typed`, which is lower case.
fn host_starts_with(url: &str, typed: &str) -> bool {
    let rest = url
        .split_once("://")
        .map_or(url, |(_, rest)| rest)
        .trim_start_matches("www.");
    rest.to_lowercase().starts_with(typed)
}

/// Up to `limit` suggestions for `typed`, best first.
pub fn suggest(
    conn: &Connection,
    typed: &str,
    now_ms: i64,
    limit: usize,
) -> Result<Vec<Suggestion>> {
    let typed = typed.trim().to_lowercase();
    if typed.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let mut by_url: HashMap<String, Suggestion> = HashMap::new();
    let mut add = |suggestion: Suggestion| {
        by_url
            .entry(suggestion.url.clone())
            .and_modify(|known| {
                known.score = known.score.max(suggestion.score);
                if suggestion.kind == SuggestionKind::Bookmark {
                    known.kind = SuggestionKind::Bookmark;
                }
                if known.title.is_empty() {
                    known.title.clone_from(&suggestion.title);
                }
            })
            .or_insert(suggestion);
    };

    let history_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<(String, String, i64, i64)> {
        Ok((
            row.get(0)?,
            row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            row.get(2)?,
            row.get(3)?,
        ))
    };
    let mut add_history = |(url, title, count, last): (String, String, i64, i64)| {
        let mut score = frecency(count, last, now_ms);
        if host_starts_with(&url, &typed) {
            score += HOST_PREFIX_BONUS;
        }
        add(Suggestion {
            url,
            title,
            kind: SuggestionKind::History,
            score,
        });
    };

    // Pages whose host starts with the text.
    let prefix = format!("{}%", like_escape(&typed));
    let by_host = conn
        .prepare(
            "SELECT url, title, visit_count, last_visit FROM history
             WHERE lower(url) LIKE 'https://' || ?1 ESCAPE '\\'
                OR lower(url) LIKE 'http://' || ?1 ESCAPE '\\'
                OR lower(url) LIKE 'https://www.' || ?1 ESCAPE '\\'
                OR lower(url) LIKE 'http://www.' || ?1 ESCAPE '\\'
             ORDER BY visit_count DESC, last_visit DESC LIMIT 20",
        )?
        .query_map([&prefix], history_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    by_host.into_iter().for_each(&mut add_history);

    // Then pages with words that start with the typed words.
    if let Some(query) = fts_query(&typed) {
        let found = conn
            .prepare(
                "SELECT h.url, h.title, h.visit_count, h.last_visit
                 FROM history_fts f JOIN history h ON h.id = f.rowid
                 WHERE history_fts MATCH ?1 ORDER BY h.last_visit DESC LIMIT 30",
            )?
            .query_map([query], history_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        found.into_iter().for_each(&mut add_history);
    }

    // Bookmarks, matched in the title or the address.
    let anywhere = format!("%{}%", like_escape(&typed));
    let marks = conn
        .prepare(
            "SELECT url, title FROM bookmarks
             WHERE kind = 'url' AND (lower(title) LIKE ?1 ESCAPE '\\' OR lower(url) LIKE ?1 ESCAPE '\\')
             LIMIT 20",
        )?
        .query_map([&anywhere], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (url, title) in marks {
        let mut score = BOOKMARK_BONUS;
        if host_starts_with(&url, &typed) {
            score += HOST_PREFIX_BONUS;
        }
        add(Suggestion {
            url,
            title,
            kind: SuggestionKind::Bookmark,
            score,
        });
    }

    let mut all: Vec<Suggestion> = by_url.into_values().collect();
    // A bookmark that is also in the history keeps its bonus on top of its frecency.
    for s in &mut all {
        if s.kind == SuggestionKind::Bookmark && s.score < HOST_PREFIX_BONUS {
            s.score += BOOKMARK_BONUS;
        }
    }
    all.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then(a.url.len().cmp(&b.url.len()))
            .then(a.url.cmp(&b.url))
    });
    all.truncate(limit);
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{bookmarks::bookmark_add_url, history::record_visit, schema::test_db};

    const NOW: i64 = 1_000 * DAY_MS;

    fn visit(conn: &Connection, url: &str, title: &str, times: usize, days_ago: i64) {
        for _ in 0..times {
            record_visit(conn, url, Some(title), NOW - days_ago * DAY_MS, "link").expect("visit");
        }
    }

    fn urls(found: &[Suggestion]) -> Vec<&str> {
        found.iter().map(|s| s.url.as_str()).collect()
    }

    #[test]
    fn typing_a_few_letters_of_a_visited_host_suggests_it() {
        let conn = test_db();
        visit(
            &conn,
            "https://www.rust-lang.org/",
            "Rust Programming Language",
            1,
            0,
        );
        visit(&conn, "https://example.com/", "Example", 5, 0);
        let found = suggest(&conn, "rus", NOW, 8).expect("suggest");
        assert_eq!(urls(&found), ["https://www.rust-lang.org/"]);
        assert_eq!(found[0].title, "Rust Programming Language");
        assert_eq!(found[0].kind, SuggestionKind::History);
    }

    #[test]
    fn matching_hosts_come_before_matches_elsewhere() {
        let conn = test_db();
        visit(
            &conn,
            "https://news.test/rust-article",
            "All about Rust",
            20,
            0,
        );
        visit(&conn, "https://rust-lang.org/", "Rust", 1, 30);
        let found = suggest(&conn, "rust", NOW, 8).expect("suggest");
        assert_eq!(
            urls(&found),
            ["https://rust-lang.org/", "https://news.test/rust-article"],
            "host first, however often the other was visited"
        );
    }

    #[test]
    fn the_title_is_searched_too_and_all_words_must_match() {
        let conn = test_db();
        visit(&conn, "https://a.test/", "Carbonara recipe", 1, 0);
        visit(&conn, "https://b.test/", "Carbonara history", 1, 0);
        assert_eq!(suggest(&conn, "carbonara", NOW, 8).expect("s").len(), 2);
        assert_eq!(
            urls(&suggest(&conn, "carbonara rec", NOW, 8).expect("s")),
            ["https://a.test/"]
        );
        assert!(suggest(&conn, "carbonara pizza", NOW, 8)
            .expect("s")
            .is_empty());
    }

    #[test]
    fn frequent_and_recent_pages_rank_higher() {
        let conn = test_db();
        visit(&conn, "https://site.test/old", "Site old", 30, 200);
        visit(&conn, "https://site.test/rare", "Site rare", 1, 0);
        visit(&conn, "https://site.test/often", "Site often", 30, 0);
        let found = suggest(&conn, "site", NOW, 8).expect("suggest");
        // All three hosts start with the text, so frecency decides.
        assert_eq!(
            urls(&found),
            [
                "https://site.test/often",
                "https://site.test/rare",
                "https://site.test/old"
            ]
        );
    }

    #[test]
    fn at_most_the_limit_is_returned() {
        let conn = test_db();
        for i in 0..20 {
            visit(&conn, &format!("https://site{i}.test/"), "Site", 1, i);
        }
        assert_eq!(suggest(&conn, "site", NOW, 8).expect("s").len(), 8);
        assert!(suggest(&conn, "site", NOW, 0).expect("s").is_empty());
    }

    #[test]
    fn bookmarks_are_suggested_even_if_never_visited_and_win_ties() {
        let conn = test_db();
        bookmark_add_url(
            &conn,
            None,
            "Docs for the thing",
            "https://docs.test/thing",
            1,
        )
        .expect("b");
        visit(&conn, "https://other.test/docs", "Docs elsewhere", 1, 0);
        let found = suggest(&conn, "docs", NOW, 8).expect("suggest");
        assert_eq!(found.len(), 2);
        assert_eq!(
            found[0].url, "https://docs.test/thing",
            "host match and bookmark"
        );
        assert_eq!(found[0].kind, SuggestionKind::Bookmark);
        assert_eq!(found[0].title, "Docs for the thing");
    }

    #[test]
    fn a_bookmarked_page_in_the_history_appears_once_as_a_bookmark() {
        let conn = test_db();
        visit(&conn, "https://x.test/page", "X page", 3, 0);
        bookmark_add_url(&conn, None, "My X", "https://x.test/page", 1).expect("b");
        let found = suggest(&conn, "x.test", NOW, 8).expect("suggest");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].kind, SuggestionKind::Bookmark);
    }

    #[test]
    fn special_characters_in_what_was_typed_are_literal() {
        let conn = test_db();
        visit(&conn, "https://a.test/100%25", "Hundred", 1, 0);
        visit(&conn, "https://b.test/", "Other", 1, 0);
        assert!(
            suggest(&conn, "%", NOW, 8).expect("s").is_empty() || {
                // "%" has no searchable word, so only the bookmark/host LIKE paths could match it.
                suggest(&conn, "%", NOW, 8)
                    .expect("s")
                    .iter()
                    .all(|s| s.url.contains('%'))
            }
        );
        assert!(suggest(&conn, "_", NOW, 8).expect("s").is_empty());
        assert!(suggest(&conn, "", NOW, 8).expect("s").is_empty());
        assert!(suggest(&conn, "   ", NOW, 8).expect("s").is_empty());
    }

    #[test]
    fn frecency_falls_with_age_and_grows_with_visits() {
        let now = 1_000 * DAY_MS;
        let at = |days: i64| now - days * DAY_MS;
        assert!(frecency(1, at(0), now) > frecency(1, at(10), now));
        assert!(frecency(1, at(10), now) > frecency(1, at(20), now));
        assert!(frecency(1, at(20), now) > frecency(1, at(60), now));
        assert!(frecency(1, at(60), now) > frecency(1, at(200), now));
        assert!(frecency(10, at(0), now) > frecency(1, at(0), now));
        // Ten times the visits is worth less than ten times the score.
        assert!(frecency(10, at(0), now) < 10.0 * frecency(1, at(0), now));
        // A clock that is behind does not break it.
        assert!(frecency(1, now + DAY_MS, now) > 0.0);
    }
}
