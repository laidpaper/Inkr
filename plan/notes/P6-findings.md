# P6 findings

## 6.1–6.4 Ad blocking
- Wiring: ADR-007. `adblock` 0.13.6 without `single-thread` (so `Engine: Send + Sync`); `ureq` 3.5
  with `native-tls` and the system's certificate store.
- The page's own document is never refused: the request whose context is "document" and whose
  address is the one being navigated to. Other documents are asked about as sub-frames.
- Request interception uses `ICoreWebView2_22::AddWebResourceRequestedFilterWithRequestSourceKinds`
  (frames and workers too), falling back to `AddWebResourceRequestedFilter`.
- Element hiding: the site's own selectors as a style added at `ContentLoading`. Not done:
  scriptlets and `$redirect` (need uBlock's resource files), generic hiding by class/id, element
  hiding inside frames (→ `backlog.md`).
- Scripted runs never download lists: `INKR_FILTER_LISTS` names local files
  (`scripts/fixtures/filters.txt`).
- Test hook: `go <url>` navigates the active tab (typing is sometimes garbled on the hidden desktop).

## 6.5–6.6 Profiles and private windows
- ADR-008: a process shows one profile (`--profile <id>`, `--private`). The profile list is
  `profiles.json` beside the profile folders; the first normal process of a profile holds
  `inkr.lock` in its folder and is the only one that restores and saves the session.
- The browser menu (the "…" button, which did nothing until now) lists windows, profiles, history,
  bookmarks and the link-tracker switch. "New profile" names it "Profile N"; renaming, recoloring
  and deleting wait for settings (P8).
- Private pages are made with `ICoreWebView2Environment10` controller options; on a runtime without
  it the page fails rather than open as a normal one.
- Private processes write no visits, titles, session, zoom or blocking choices. Bookmarks made there
  are kept (asked for explicitly).
- Scripted runs: a started process gets its own command file and log
  (`<commands>.<profile>[.private][.log]`).

## 6.7–6.8 Clearing data and privacy defaults
- `inkr://clear-data` is a page like history. Our database is cleared directly; the engine's data
  through a page made for the purpose (id `TabId(u64::MAX)`, never shown, closed when done), because
  the page in front may be an internal one with no engine behind it.
- Clearing history also empties the list Ctrl+Shift+T reopens from. Bookmarks are never touched.
- "Remove link trackers" is a switch in the browser menu, off by default. A navigation that carries
  a body (a form being sent) is left alone.

## Generic hiding, scriptlets, the global switch (2026-12-03)
- Generic hiding: `blocker/src/collector.js` reports new class names and ids through
  `chrome.webview.postMessage`; Rust answers with a style (`hidden_class_id_selectors`). Top-level
  document only. A page can send such messages itself and gets nothing but list selectors.
- Scriptlets are registered with `AddScriptToExecuteOnDocumentCreated` at `NavigationStarting`,
  wrapped in a host-name check, and replaced at the next navigation. Registration is asynchronous;
  on the local test server it was in place before the page's first script, but WebView2 does not
  promise that.
- "Block ads and trackers" is kept in `kv` (`blocking_off`). Other running processes (profiles) read
  it at their next start. A private process does not save it.
- Test trap: a click that misses the shield onto the profile chip opens the browser menu and can
  start a private window, whose process then keeps `run-hidden.ps1`'s output file open; later runs
  reprint the old output within a second. `p6-smoke` now stops such processes.
- dailymail.co.uk with the saved real lists: 22 requests refused, page looks intact. The load-time
  budget was not re-measured after these changes.

## Real scriptlets (2026-12-03, ADR-009)
- `scripts/scriptlets-real.ps1` (downloads): 35 modules (348 KB), `filters.txt` 455 KB,
  `quick-fixes.txt` 79 KB; 153 resources; `set-constant`, `abort-on-property-read` and
  `json-prune` take effect before a page's first script; `trusted-set-cookie` is refused.
- The first navigation of a new page could arrive before the script was registered (about 100 ms
  that once, about 10 ms later). Navigations the browser starts now register first and navigate
  from the completion handler. Holding the document request with a deferral instead hangs the
  page: the registration does not finish meanwhile. Navigations the page starts itself were in time
  in every try (also across sites), but WebView2 does not promise it.
- YouTube's and the Daily Mail's front pages load normally. Video ads were not tested.

## Verification state (2026-12-02)
- `scripts/p6-smoke.ps1` passes, and so do the tabs, p3, windows, p5 and lifecycle scripts (p3's
  click on the zoom badge moved: the shield now sits between it and the star).
- Overhead: `notes/perf.md`. A release build with `test-hook`, when scripted, logs to the console.
- Real lists (2026-12-03, `scripts/filters-real.ps1`, the download approved by the user): EasyList
  (2.1 MB) and EasyPrivacy (1.5 MB) downloaded by the app in 0.4 s and 0.3 s, compiled in 78 ms,
  cache 6.1 MB, loaded in 4.1-5.2 ms on five starts.
- dailymail.co.uk: 22 requests refused; the banner under the menu, the "Advertisement" slots and the
  floating video are gone, and come back when blocking is switched off for the site (judged from
  the captures). The site's own subscription promotion stays.
- Not checked by hand: other sites, whether anything on a page breaks with blocking on, video ads
  inside players.
