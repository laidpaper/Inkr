# P5 — History, Bookmarks, Sessions

**Goal:** The browser remembers: session restore, history, bookmarks, omnibox suggestions,
per-site zoom.

## Tasks

### 5.1 Storage crate
- [x] `crates/storage` with `rusqlite` (`bundled`). DB at
      `%LOCALAPPDATA%\Inkr\Profiles\<profile>\inkr.db`.
- [x] `PRAGMA journal_mode=WAL; synchronous=NORMAL;`.
- [x] Simple migration system: `user_version` pragma + ordered SQL migrations in code.
- [x] All DB access on a **dedicated background thread** (`std::thread` + channel of commands
      with oneshot replies). UI never blocks on SQLite.

### 5.2 Schema (v1)
```sql
CREATE TABLE history (
  id INTEGER PRIMARY KEY, url TEXT NOT NULL UNIQUE, title TEXT,
  visit_count INTEGER NOT NULL DEFAULT 0, last_visit INTEGER NOT NULL  -- unix ms
);
CREATE TABLE visits (id INTEGER PRIMARY KEY, history_id INTEGER NOT NULL REFERENCES history(id) ON DELETE CASCADE,
  visited_at INTEGER NOT NULL, transition TEXT);
CREATE INDEX visits_time ON visits(visited_at);
CREATE TABLE bookmarks (
  id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES bookmarks(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK(kind IN ('folder','url')), title TEXT NOT NULL, url TEXT,
  position INTEGER NOT NULL, created_at INTEGER NOT NULL
);
CREATE TABLE site_settings (host TEXT PRIMARY KEY, zoom REAL, adblock_enabled INTEGER);
CREATE TABLE kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);   -- settings JSON, etc.
-- Full-text search for omnibox:
CREATE VIRTUAL TABLE history_fts USING fts5(url, title, content='history', content_rowid='id');
```

### 5.3 History
- [x] Record visit on `NavigationCompleted` success for top-level navigations (skip
      `about:`, `edge:`, `view-source:`, data URLs). Update title on `TitleChanged`.
- [x] History page (GPUI, opened as an internal "tab kind" that hides the WebView): list by day,
      search, delete entry, clear range.
- [x] Ctrl+H opens it. _(`scripts/p5-smoke.ps1` checks recording, the page, search, delete and clear.)_

### 5.4 Bookmarks
- [x] Star button in omnibox (filled if bookmarked); Ctrl+D bookmarks current page. _(Ctrl+D and the star toggle: a second press removes the bookmark.)_
- [x] Bookmarks bar under toolbar (toggle Ctrl+Shift+B) — shrinks content area (airspace).
- [x] Bookmarks manager (GPUI internal page): folders, rename, delete, drag reorder. _(Ctrl+Shift+O. Checked by `scripts/p5-smoke.ps1`; drag onto a folder and rename were exercised, reordering within a list only by unit tests.)_
- [ ] Import from Chrome/Edge `Bookmarks` JSON file (backlog if time is short). _(Not done: it needs a file picker; moved to the backlog.)_

### 5.5 Session restore
- [x] Persist session (windows → tabs: url, title, pinned, active index, zoom) to `kv` as JSON,
      debounced 2 s after changes and on clean exit.
- [x] On startup restore all tabs as **Discarded** except active (P4 lazy tabs). _(`scripts/p5-smoke.ps1`: same tabs, order, pin and front tab after a restart; one page created, the others load when switched to.)_
- [x] Setting: "On startup: restore previous session / open new tab". _(A `startup` value in `kv` (`new_tab` or anything else); the settings page that edits it comes with P8.)_
- [x] Crash safety: since writes are debounced, a crash loses ≤ 2 s.

### 5.6 Omnibox suggestions
- [x] As user types: query `history_fts` + bookmarks (prefix match on host first, then FTS),
      rank by frecency (visit_count, recency), max 8. Top suggestion can inline-autocomplete host.
- [x] Dropdown rendered per ADR-004 (popup window under omnibox). Arrow keys navigate, Enter
      opens, Shift+Delete removes a history entry.
- [ ] Optional search-engine suggestions (DuckDuckGo `ac/` endpoint) behind a setting, default off _(not done: needs the settings page of P8 and a network call; in `backlog.md`)_
      (privacy).

### 5.7 Per-site zoom
- [x] Save zoom per host in `site_settings`; apply on navigation to that host. _(`site_zoom` keeps the table in memory; checked by `p5-smoke.ps1` with two host names.)_

## Acceptance
- [x] Close and reopen browser → same tabs, same order, active tab loads, others load on click.
- [x] Typing `rus` suggests rust-lang.org after visiting it; Enter opens it. _(Checked with the local fixture site: `loc` lists it, Down + Enter opens it.)_
- [x] Bookmark, see star filled, appears in bar and manager; survives restart.
- [x] History page search finds pages by title word.
- [x] `cargo test -p inkr-storage` passes (in-memory DB tests for every query).
