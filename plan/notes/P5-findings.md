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
