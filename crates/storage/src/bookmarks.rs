//! Bookmarks: a tree of folders and addresses. A node with no parent is at the top level (the
//! bookmarks bar). Siblings are ordered by `position`, kept as 0, 1, 2, … without gaps.

use rusqlite::{Connection, OptionalExtension};

use crate::{Result, StorageError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookmarkKind {
    Folder,
    Url,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkNode {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub kind: BookmarkKind,
    pub title: String,
    /// `Some` for an address, `None` for a folder.
    pub url: Option<String>,
    pub position: i64,
    /// Unix milliseconds.
    pub created_at: i64,
}

const COLUMNS: &str = "id, parent_id, kind, title, url, position, created_at";

fn node(row: &rusqlite::Row<'_>) -> rusqlite::Result<BookmarkNode> {
    let kind: String = row.get(2)?;
    Ok(BookmarkNode {
        id: row.get(0)?,
        parent_id: row.get(1)?,
        kind: if kind == "folder" {
            BookmarkKind::Folder
        } else {
            BookmarkKind::Url
        },
        title: row.get(3)?,
        url: row.get(4)?,
        position: row.get(5)?,
        created_at: row.get(6)?,
    })
}

fn next_position(conn: &Connection, parent: Option<i64>) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT coalesce(max(position) + 1, 0) FROM bookmarks WHERE parent_id IS ?1",
        [parent],
        |r| r.get(0),
    )?)
}

/// Numbers the children of `parent` 0, 1, 2, … in their current order.
fn renumber(conn: &Connection, parent: Option<i64>) -> Result<()> {
    let ids: Vec<i64> = conn
        .prepare("SELECT id FROM bookmarks WHERE parent_id IS ?1 ORDER BY position, id")?
        .query_map([parent], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for (index, id) in ids.into_iter().enumerate() {
        conn.execute(
            "UPDATE bookmarks SET position = ?2 WHERE id = ?1 AND position != ?2",
            (id, index as i64),
        )?;
    }
    Ok(())
}

fn require_folder(conn: &Connection, parent: Option<i64>) -> Result<()> {
    let Some(parent) = parent else {
        return Ok(());
    };
    let kind: Option<String> = conn
        .query_row("SELECT kind FROM bookmarks WHERE id = ?1", [parent], |r| {
            r.get(0)
        })
        .optional()?;
    match kind.as_deref() {
        Some("folder") => Ok(()),
        Some(_) => Err(StorageError::Invalid(
            "a bookmark cannot go inside an address",
        )),
        None => Err(StorageError::Invalid("no such folder")),
    }
}

/// Adds an address at the end of `parent`'s children.
pub fn bookmark_add_url(
    conn: &Connection,
    parent: Option<i64>,
    title: &str,
    url: &str,
    now_ms: i64,
) -> Result<i64> {
    require_folder(conn, parent)?;
    let position = next_position(conn, parent)?;
    conn.execute(
        "INSERT INTO bookmarks(parent_id, kind, title, url, position, created_at)
         VALUES (?1, 'url', ?2, ?3, ?4, ?5)",
        (parent, title, url, position, now_ms),
    )?;
    Ok(conn.last_insert_rowid())
}

/// Adds an empty folder at the end of `parent`'s children.
pub fn bookmark_add_folder(
    conn: &Connection,
    parent: Option<i64>,
    title: &str,
    now_ms: i64,
) -> Result<i64> {
    require_folder(conn, parent)?;
    let position = next_position(conn, parent)?;
    conn.execute(
        "INSERT INTO bookmarks(parent_id, kind, title, position, created_at)
         VALUES (?1, 'folder', ?2, ?3, ?4)",
        (parent, title, position, now_ms),
    )?;
    Ok(conn.last_insert_rowid())
}

/// The children of `parent` (`None`: the top level), in order.
pub fn bookmark_children(conn: &Connection, parent: Option<i64>) -> Result<Vec<BookmarkNode>> {
    Ok(conn
        .prepare(&format!(
            "SELECT {COLUMNS} FROM bookmarks WHERE parent_id IS ?1 ORDER BY position, id"
        ))?
        .query_map([parent], node)?
        .collect::<rusqlite::Result<_>>()?)
}

/// Every node, parents before their children's order within each parent.
pub fn bookmark_all(conn: &Connection) -> Result<Vec<BookmarkNode>> {
    Ok(conn
        .prepare(&format!(
            "SELECT {COLUMNS} FROM bookmarks ORDER BY coalesce(parent_id, 0), position, id"
        ))?
        .query_map([], node)?
        .collect::<rusqlite::Result<_>>()?)
}

/// The bookmarks of an address (the same page may be bookmarked in several folders).
pub fn bookmarks_for_url(conn: &Connection, url: &str) -> Result<Vec<BookmarkNode>> {
    Ok(conn
        .prepare(&format!(
            "SELECT {COLUMNS} FROM bookmarks WHERE kind = 'url' AND url = ?1 ORDER BY id"
        ))?
        .query_map([url], node)?
        .collect::<rusqlite::Result<_>>()?)
}

/// Every bookmarked address, to know which pages get a filled star.
pub fn bookmarked_urls(conn: &Connection) -> Result<Vec<String>> {
    Ok(conn
        .prepare("SELECT DISTINCT url FROM bookmarks WHERE kind = 'url'")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}

pub fn bookmark_rename(conn: &Connection, id: i64, title: &str) -> Result<bool> {
    Ok(conn.execute("UPDATE bookmarks SET title = ?2 WHERE id = ?1", (id, title))? > 0)
}

/// Removes a node, and everything in it if it is a folder.
pub fn bookmark_delete(conn: &Connection, id: i64) -> Result<bool> {
    let tx = conn.unchecked_transaction()?;
    let parent: Option<Option<i64>> = tx
        .query_row("SELECT parent_id FROM bookmarks WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?;
    let Some(parent) = parent else {
        return Ok(false);
    };
    tx.execute("DELETE FROM bookmarks WHERE id = ?1", [id])?;
    renumber(&tx, parent)?;
    tx.commit()?;
    Ok(true)
}

/// Removes every bookmark of an address. Returns how many there were.
pub fn bookmark_delete_url(conn: &Connection, url: &str) -> Result<usize> {
    let tx = conn.unchecked_transaction()?;
    let parents: Vec<Option<i64>> = tx
        .prepare("SELECT DISTINCT parent_id FROM bookmarks WHERE kind = 'url' AND url = ?1")?
        .query_map([url], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let removed = tx.execute(
        "DELETE FROM bookmarks WHERE kind = 'url' AND url = ?1",
        [url],
    )?;
    for parent in parents {
        renumber(&tx, parent)?;
    }
    tx.commit()?;
    Ok(removed)
}

/// Moves a node to `index` among the children of `new_parent` (clamped to the end). A folder
/// cannot go into itself or into anything inside it.
pub fn bookmark_move(
    conn: &Connection,
    id: i64,
    new_parent: Option<i64>,
    index: usize,
) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    let old_parent: Option<Option<i64>> = tx
        .query_row("SELECT parent_id FROM bookmarks WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?;
    let Some(old_parent) = old_parent else {
        return Err(StorageError::Invalid("no such bookmark"));
    };
    require_folder(&tx, new_parent)?;
    // Walk up from the new parent: meeting `id` on the way means a loop.
    let mut at = new_parent;
    while let Some(current) = at {
        if current == id {
            return Err(StorageError::Invalid("a folder cannot go inside itself"));
        }
        at = tx.query_row(
            "SELECT parent_id FROM bookmarks WHERE id = ?1",
            [current],
            |r| r.get(0),
        )?;
    }

    // The two orders, worked out in memory without the moved node: where it came from, and where
    // it goes (`index` among what is there).
    let children = |parent: Option<i64>| -> Result<Vec<i64>> {
        Ok(tx
            .prepare(
                "SELECT id FROM bookmarks WHERE parent_id IS ?1 AND id != ?2 ORDER BY position, id",
            )?
            .query_map((parent, id), |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    };
    let old_order = children(old_parent)?;
    let mut new_order = if new_parent == old_parent {
        old_order.clone()
    } else {
        children(new_parent)?
    };
    new_order.insert(index.min(new_order.len()), id);
    let write = |parent: Option<i64>, order: &[i64]| -> Result<()> {
        for (position, node) in order.iter().enumerate() {
            tx.execute(
                "UPDATE bookmarks SET parent_id = ?2, position = ?3 WHERE id = ?1",
                (node, parent, position as i64),
            )?;
        }
        Ok(())
    };
    if new_parent != old_parent {
        write(old_parent, &old_order)?;
    }
    write(new_parent, &new_order)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::test_db;

    fn titles(conn: &Connection, parent: Option<i64>) -> Vec<String> {
        bookmark_children(conn, parent)
            .expect("children")
            .into_iter()
            .map(|n| n.title)
            .collect()
    }

    fn positions(conn: &Connection, parent: Option<i64>) -> Vec<i64> {
        bookmark_children(conn, parent)
            .expect("children")
            .into_iter()
            .map(|n| n.position)
            .collect()
    }

    #[test]
    fn nodes_are_added_in_order_with_their_kind() {
        let conn = test_db();
        let folder = bookmark_add_folder(&conn, None, "News", 1).expect("folder");
        let a = bookmark_add_url(&conn, None, "A", "https://a.test/", 2).expect("url");
        bookmark_add_url(&conn, Some(folder), "In folder", "https://f.test/", 3).expect("url");
        assert_eq!(titles(&conn, None), ["News", "A"]);
        assert_eq!(titles(&conn, Some(folder)), ["In folder"]);
        let nodes = bookmark_children(&conn, None).expect("children");
        assert_eq!(nodes[0].kind, BookmarkKind::Folder);
        assert_eq!(nodes[0].url, None);
        assert_eq!(
            (nodes[1].id, nodes[1].url.as_deref()),
            (a, Some("https://a.test/"))
        );
        assert_eq!(nodes[1].created_at, 2);
        assert_eq!(bookmark_all(&conn).expect("all").len(), 3);
    }

    #[test]
    fn only_folders_can_hold_things() {
        let conn = test_db();
        let url = bookmark_add_url(&conn, None, "A", "https://a.test/", 1).expect("url");
        assert!(bookmark_add_url(&conn, Some(url), "B", "https://b.test/", 1).is_err());
        assert!(bookmark_add_folder(&conn, Some(999), "X", 1).is_err());
        assert_eq!(titles(&conn, None), ["A"]);
    }

    #[test]
    fn urls_are_found_and_may_be_bookmarked_twice() {
        let conn = test_db();
        let folder = bookmark_add_folder(&conn, None, "F", 1).expect("folder");
        bookmark_add_url(&conn, None, "A", "https://a.test/", 1).expect("url");
        bookmark_add_url(&conn, Some(folder), "A again", "https://a.test/", 1).expect("url");
        bookmark_add_url(&conn, None, "B", "https://b.test/", 1).expect("url");
        assert_eq!(
            bookmarks_for_url(&conn, "https://a.test/")
                .expect("find")
                .len(),
            2
        );
        assert!(bookmarks_for_url(&conn, "https://c.test/")
            .expect("find")
            .is_empty());
        let mut urls = bookmarked_urls(&conn).expect("urls");
        urls.sort();
        assert_eq!(urls, ["https://a.test/", "https://b.test/"]);
    }

    #[test]
    fn renaming() {
        let conn = test_db();
        let id = bookmark_add_url(&conn, None, "Old", "https://a.test/", 1).expect("url");
        assert!(bookmark_rename(&conn, id, "New").expect("rename"));
        assert!(!bookmark_rename(&conn, 999, "x").expect("unknown"));
        assert_eq!(titles(&conn, None), ["New"]);
    }

    #[test]
    fn deleting_closes_the_gap_and_takes_a_folders_contents_along() {
        let conn = test_db();
        let a = bookmark_add_url(&conn, None, "A", "https://a.test/", 1).expect("a");
        let folder = bookmark_add_folder(&conn, None, "F", 1).expect("f");
        bookmark_add_url(&conn, None, "C", "https://c.test/", 1).expect("c");
        bookmark_add_url(&conn, Some(folder), "Inside", "https://i.test/", 1).expect("i");
        assert!(bookmark_delete(&conn, a).expect("delete"));
        assert_eq!(positions(&conn, None), [0, 1], "no gap");
        assert!(bookmark_delete(&conn, folder).expect("delete folder"));
        assert_eq!(titles(&conn, None), ["C"]);
        assert_eq!(
            bookmark_all(&conn).expect("all").len(),
            1,
            "its contents went too"
        );
        assert!(!bookmark_delete(&conn, 999).expect("unknown"));
    }

    #[test]
    fn deleting_by_address_removes_every_copy() {
        let conn = test_db();
        let folder = bookmark_add_folder(&conn, None, "F", 1).expect("f");
        bookmark_add_url(&conn, None, "A", "https://a.test/", 1).expect("a");
        bookmark_add_url(&conn, Some(folder), "A2", "https://a.test/", 1).expect("a2");
        bookmark_add_url(&conn, Some(folder), "B", "https://b.test/", 1).expect("b");
        assert_eq!(
            bookmark_delete_url(&conn, "https://a.test/").expect("delete"),
            2
        );
        assert_eq!(
            bookmark_delete_url(&conn, "https://a.test/").expect("again"),
            0
        );
        assert_eq!(titles(&conn, Some(folder)), ["B"]);
        assert_eq!(positions(&conn, Some(folder)), [0]);
    }

    fn row_of_four(conn: &Connection) -> Vec<i64> {
        ["A", "B", "C", "D"]
            .iter()
            .map(|t| {
                bookmark_add_url(conn, None, t, &format!("https://{t}.test/"), 1).expect("add")
            })
            .collect()
    }

    #[test]
    fn moving_within_a_parent_reorders() {
        // (id index, to index, expected order)
        let cases = [
            (0, 2, "BCAD"),
            (3, 0, "DABC"),
            (1, 1, "ABCD"),
            (0, 99, "BCDA"),
            (2, 1, "ACBD"),
        ];
        for (from, to, expected) in cases {
            let conn = test_db();
            let ids = row_of_four(&conn);
            bookmark_move(&conn, ids[from], None, to).expect("move");
            assert_eq!(
                titles(&conn, None).concat(),
                expected,
                "move {from} to {to}"
            );
            assert_eq!(positions(&conn, None), [0, 1, 2, 3]);
        }
    }

    #[test]
    fn moving_into_and_out_of_a_folder() {
        let conn = test_db();
        let ids = row_of_four(&conn);
        let folder = bookmark_add_folder(&conn, None, "F", 1).expect("folder");
        bookmark_move(&conn, ids[1], Some(folder), 0).expect("into");
        bookmark_move(&conn, ids[3], Some(folder), 0).expect("into, first");
        assert_eq!(titles(&conn, Some(folder)), ["D", "B"]);
        assert_eq!(titles(&conn, None), ["A", "C", "F"]);
        assert_eq!(positions(&conn, None), [0, 1, 2], "the gap closed");
        bookmark_move(&conn, ids[1], None, 0).expect("out");
        assert_eq!(titles(&conn, None), ["B", "A", "C", "F"]);
        assert_eq!(titles(&conn, Some(folder)), ["D"]);
    }

    #[test]
    fn a_folder_cannot_go_into_itself_or_its_own_contents() {
        let conn = test_db();
        let outer = bookmark_add_folder(&conn, None, "Outer", 1).expect("outer");
        let inner = bookmark_add_folder(&conn, Some(outer), "Inner", 1).expect("inner");
        assert!(bookmark_move(&conn, outer, Some(outer), 0).is_err());
        assert!(bookmark_move(&conn, outer, Some(inner), 0).is_err());
        assert!(bookmark_move(&conn, 999, None, 0).is_err());
        // Nothing moved, and a legal move still works.
        assert_eq!(titles(&conn, None), ["Outer"]);
        assert_eq!(titles(&conn, Some(outer)), ["Inner"]);
        bookmark_move(&conn, inner, None, 0).expect("out");
        assert_eq!(titles(&conn, None), ["Inner", "Outer"]);
    }
}
