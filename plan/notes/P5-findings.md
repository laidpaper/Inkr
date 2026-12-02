# P5 findings

## 5.1–5.2 Storage crate
- `crates/storage` is the package **`inkr-storage`** (like the other crates); the plan's
  `cargo test -p storage` is `cargo test -p inkr-storage`. rusqlite 0.43 with `bundled` (SQLite
  with FTS5 built in); it compiles with the MSVC toolchain already needed for the rest.
- Every query is a plain function over `&Connection` (`inkr_storage::queries::*`), tested against an
  in-memory database (39 tests). `Storage` is the handle to the one background thread: `call`
  (returns a future, the job is queued at once), `run` (fire and forget, failures logged),
  `call_blocking`/`flush` (tests and shutdown only). The thread ends, after finishing its queue,
  when the last clone is dropped.
- Schema v1 is the plan's, plus indexes (`visits_history`, `history_last_visit`, `bookmarks_*`)
  and the three triggers that keep `history_fts` (external content) in step with `history`; the
  update trigger fires only on `url`/`title`, so counting a visit does not reindex.
- Migrations are an ordered list in `schema.rs`, one transaction each, `user_version` says how many
  ran. A database from a newer version is refused (`TooNew`), not guessed at.
- History: one row per address plus a row per visit. Clearing a time range recomputes the count and
  last visit of addresses that keep visits outside it, and removes those with none left.
- Suggestions rank pages whose host (without `www.`) starts with the typed text first (a fixed bonus),
  then by frecency (recency bucket × (1 + ln visits)); a bookmark gets a bonus and wins its tie; the
  same address from history and bookmarks appears once.
- Bookmarks: positions are 0..n without gaps per parent; moving works on in-memory orders (a first
  version that parked the node at the top level corrupted a move within the top level: caught by
  thinking it through before the test existed, and covered by the move tests).

## 5.3 History
- **Internal pages** are tabs whose address starts with `inkr://` (`core::internal`): they have no
  WebView2 page (`reconcile_pages` skips them and closes the page of a tab that navigates to one),
  GPUI draws them in the content area (no airspace problem), and the lifecycle planner leaves them
  alone. Navigating from one to a web address creates the page with that address as its first
  navigation. Ctrl+H switches to the history tab if one exists, else opens one next to the active
  tab. An unknown `inkr://…` address shows a "No such page" message instead of going to the web.
- A visit is recorded when a page finishes loading successfully, if its address is `http(s)` or
  `file` (`is_recordable`); the title is updated when it changes. The transition is always "link"
  for now. Reloads count as visits.
- The history page is a list of up to 500 rows under a heading per local day. The local offset comes
  from the `time` crate (`data::local_offset_secs`), the day arithmetic is in `core::datefmt`. The
  list is virtualized (`uniform_list`); **rows must be `w_full()`**: inside a `uniform_list` an item
  is as wide as its content otherwise, so hover and clicks missed most of the row.
- Opening the database happens on its own thread (no disk wait before the first frame) and a
  corrupt file is moved aside and replaced; a database from a newer version is left alone and the
  run uses memory (see `storage::db`).
- **Scripted runs use a profile folder of their own** (`INKR_PROFILE_DIR`, debug / `test-hook`
  builds), so they never touch the user's history, bookmarks or saved session. Every script sets it.
- `dump` (test hook) writes the window's tabs and the database's counts to the log.

## 5.4 Bookmarks
- One model for the whole app (`app::bookmarks::Bookmarks`, a GPUI entity): it reads the tree from
  the database, every change goes through the database and then reloads, and each window observes
  it, so a bookmark added in one window shows in all of them. The star is optimistic (the address
  set is updated before the database answers).
- Ctrl+D / the star toggle (a second press removes every bookmark of that address); Ctrl+Shift+B
  shows or hides the bar (kept in `kv`, shown until the user hides it); Ctrl+Shift+O opens the manager
  (`inkr://bookmarks`). Only `http(s)` and `file` pages can be bookmarked (the star is hidden on others).
- The bar shows the top level; a folder opens a menu with its addresses (nested folders are listed
  greyed out); middle click opens in the background; right click gives Open / Open in new tab / Delete.
  The bar sits above the page (the page loses 36 px), so it needs no popup.
- The manager lists the whole tree with indentation. Rename uses an inline field; **its text is
  selected from the next frame** (the field only exists while renaming, so selecting right away finds
  nothing). Drag and drop: onto an address puts the bookmark before it, onto a folder at the end of
  it, onto the strip at the bottom at the end of the top level. `drop_destination` (tested) works out
  the index *without* the dragged row, as `bookmark_move` expects.
- A small change that fell out of this: **`open_popup_menu`** is the one place that opens a menu in
  its own window (tab menu, bar menus); the tab menu now only supplies items and what to do.
- Found: GPUI panics ("hover style already set") if an element gets `.hover(...)` twice.
- Scripted runs (`p5-smoke.ps1`) cover: star, Ctrl+D both ways, bar toggle, new folder, rename, drag
  onto a folder, delete, a restart keeping everything, a bar folder menu.

## 5.5 Session restore
- `core::session` (`SessionSnapshot`, JSON, version 1; a newer version, damage or no tab = nothing
  to restore) and `BrowserState::snapshot` / `from_snapshot`. Blank tabs are not saved. The front tab
  is live, others `Discarded`; internal pages are live (they have no page to wait for).
- `app::session` holds what every window last reported (in opening order) and writes it to `kv`
  2 s after the last change (`save_soon`) and at once when the last window closes. The last window
  stays in the saved session; other windows leave it when they close. `Startup::AwaitSession`: the
  first window shows chrome only until the saved session has been read, so there is no flash of a
  new tab.
- **Scripted tests now run on a hidden desktop** (`scripts/run-hidden.ps1 <script>`): `CreateDesktop`
  + `CreateProcess` with `lpDesktop`, so the app's window and menus never show on the user's screen.
  Learned there: `Process.MainWindowHandle` can return an overlay window (so
  `scripts/window-find.ps1` finds the window by class `Zed::Window`); GPUI logs "unable to get
  cursor position" (no input desktop; harmless); a window that is never activated does not take
  typed text, so `Start-App` posts WM_ACTIVATE / WM_SETFOCUS after the page is ready.
