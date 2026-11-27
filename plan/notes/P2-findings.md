# P2 findings (2026-11-27)

## Built
- **core:** `TabEvent { tab, event }`; `EngineEvent` gained `FaviconChanged`, `NewWindowRequested
  { url, user_initiated }`, `CloseRequested`, `FullscreenChanged`, `ProcessFailed`, and
  `LoadingChanged.http_status`; `Tab.crashed`; `BrowserState::apply(tab, event)` updates exactly the
  tagged tab and ignores unknown ones. 32 unit tests.
- **engine:** `EngineHost` (shared environment) -> `create_page(tab, url) -> PageHandle`.
  `PageHandle` is `Pending(queue) | Ready | Closed`; commands issued early are queued and replayed
  in order; `Ready`'s `Drop` removes every handler and closes the controller, so a closed tab, a
  failed setup and window shutdown all clean up the same way. Bounds/visibility are de-duplicated
  (the content area reports its rectangle every frame). Handlers live in `webview2/handlers.rs`.
- **app:** `BrowserWindow` keeps `HashMap<TabId, PageHandle>`. Every tab operation changes the
  model and then calls `reconcile_pages()`, which creates missing pages, closes orphaned ones and
  shows exactly the active, non-crashed page. Crash page, favicon cache and `target=_blank` -> tab.

## Findings
- **New pages are visible by default**: each controller is hidden (`SetIsVisible(false)`) as soon
  as it exists, and `reconcile_pages` shows the active one, so two pages never stack.
- **A new tab must sync the omnibox before focusing it.** `focus_and_select` copies the omnibox's
  *current* URL into the input; with the order reversed, the new tab's input started with the
  previous tab's URL and typed text was appended to it (found by the smoke test).
- **New tabs open right after the active tab** (`open_tab(url, after)`), as in Chrome, not at the
  end. A script must make the last tab active first if it wants to append.
- WebView2 raised `NewWindowRequested` **once** per request. An apparent duplicate in testing was
  my script reloading the opener page (its `load` handler asked for a window again). No dedupe.
- Scripted (non-user-initiated) new-window requests are currently honored; the flag is on the
  event so P7 can add a popup blocker (task added to P7).
- `NewWindowRequested` URLs are limited to `http(s)` and `about:blank` before opening a tab, so a
  page cannot use `window.open` to reach `file:` or `javascript:`.
- Renderer death hit exactly one tab in testing (tab 1); the active tab and its page kept working.
  Only `BrowserProcessExited` and `RenderProcessExited` mark a tab crashed; unresponsive renderers
  and GPU/utility process exits are logged and ignored.
- `PrintWindow` **does** capture the WebView2 page here (it did not matter in P0, where
  DirectComposition was hiding the page), which makes visual checks possible without the window on
  screen.
- The app logs to **stdout** (`tracing_subscriber::fmt` default). Redirect stdout, not stderr.

## Verified (`scripts/tabs-smoke.ps1`, window messages only, off-screen window)
Four sites in four tabs with the right title per tab; switching returns the same page (not
reloaded); closing the active tab activates its right neighbour; a page-requested new window opens a
tab right after the opener; killing a renderer crashes only the tab(s) on that process and shows the
"This page stopped working." page with a Reload button; Reload recovers; a burst of 12 new tabs
(16 total) loses none and logs no error; closing the window exits cleanly and leaves no WebView2
process of this profile behind. Favicons appear in the tab strip.

## Not verified (needs a real keyboard/mouse)
Ctrl+T / Ctrl+Shift+T (modifier keys cannot be posted); a real click on a link inside a page;
switching feel ("instantly" was not measured); display scales other than 100%.
