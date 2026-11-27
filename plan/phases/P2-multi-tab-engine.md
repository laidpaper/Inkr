# P2 — Multi-Tab Engine

**Goal:** One WebView2 controller per tab sharing one environment; switching, opening and
closing tabs works; every engine event is routed to the right tab.

**Read first:** `01-architecture.md` → "Engine abstraction", "Threading model", "Data flow".

## Tasks

### 2.1 Engine API shape
- [ ] `engine::EngineEvent` enum (architecture doc) and `TabEvent { tab: TabId, event: EngineEvent }`.
- [ ] `EngineHost` (one per window for now; per profile in P6):
      `new(profile_dir, parent_hwnd, sender) -> Self` — starts async environment creation.
      `create_page(tab: TabId, initial_url: Option<String>) -> PageHandle`.
- [ ] `PageHandle` implements `PageView`. Internally `Rc<RefCell<PageInner>>` with
      `state: Pending { queued: Vec<Cmd> } | Ready { controller, webview, tokens } | Closed`.
      Commands issued while Pending are queued and replayed in order on ready.
- [ ] If the environment isn't ready yet, `create_page` queues the controller creation too.

### 2.2 Event handlers per page (`webview2/handlers.rs`)
- [ ] `SourceChanged` → `UrlChanged(webview.Source())`
- [ ] `NavigationStarting` → `LoadingChanged { loading: true, .. }`
- [ ] `NavigationCompleted` → `LoadingChanged { loading: false, success: IsSuccess, http_status }`
      (`ICoreWebView2NavigationCompletedEventArgs2::HttpStatusCode`).
- [ ] `DocumentTitleChanged` → `TitleChanged`
- [ ] `HistoryChanged` → `HistoryChanged { CanGoBack, CanGoForward }`
- [ ] `FaviconChanged` → `ICoreWebView2_15::GetFavicon(PNG)` → read stream into bytes on
      completion → `FaviconChanged(bytes)`. (Do decoding to GPUI image in the UI layer.)
- [ ] `NewWindowRequested` → simple approach: `put_Handled(true)` (cancel popup window), emit
      `NewWindowRequested { url }`; app opens a new tab after the current one and navigates.
- [ ] `WindowCloseRequested` → `CloseRequested`
- [ ] `ProcessFailed` → `ProcessFailed { kind }`
- [ ] `ContainsFullScreenElementChanged` → `FullscreenChanged`
- [ ] All closures capture `Weak` + `TabId` + `sender.clone()`; store tokens; remove in `close()`.

### 2.3 App integration
- [ ] `BrowserWindow` owns `EngineHost`, `BrowserState`, and `HashMap<TabId, PageHandle>`.
- [ ] Open tab: `state.open_tab` → `engine.create_page` → set bounds + visible if active.
- [ ] Activate tab: old page `set_visible(false)`, new page `set_bounds(current_rect)` +
      `set_visible(true)` + `focus()` (unless omnibox is focused, e.g. new tab).
- [ ] Close tab: `page.close()` (removes handlers, `Close()` on controller), drop handle,
      push to `closed_stack` (url, title, index).
- [ ] Event pump: `TabEvent` → `state.apply(tab, event)`; ignore events for unknown/closed tabs.
- [ ] New tab page: for now `about:blank` with omnibox focused. (A GPUI-native new-tab page
      is a backlog item — it would need the WebView hidden.)

### 2.4 Tab UI details
- [ ] Favicons rendered in tab strip (GPUI `img` from PNG bytes; cache per tab).
- [ ] Window title = active tab title + " — V-Browser".
- [ ] Crashed tab: content area shows a GPUI message "This page crashed" + Reload button
      (hide the WebView for that tab while showing it).

### 2.5 Robustness
- [ ] Closing the window: close all pages cleanly before exit.
- [ ] Opening 20 tabs quickly (hold Ctrl+T) doesn't crash or misroute events.
- [ ] Environment creation failure (runtime missing) → log + GPUI error text in content area
      (polished dialog comes in P8).

## Acceptance
- [ ] Open 5 tabs with different sites; switching shows the right page instantly; titles and
      favicons correct in each tab.
- [ ] A `target=_blank` link opens a new tab next to the current one.
- [ ] Close active tab → right neighbor activates; Ctrl+Shift+T restores it with its URL.
- [ ] Killing a renderer process (Task Manager → a `msedgewebview2.exe` renderer) shows the
      crash UI for affected tab(s) only; Reload recovers.
- [ ] No event is applied to the wrong tab (spot-check with logs).

## Pitfalls
- Only one controller should be visible at a time; a forgotten `put_IsVisible(false)` shows two
  pages stacked (only the top one visible but both consuming input/CPU).
- Controllers keep a ref on the parent HWND; always `Close()` them before the GPUI window dies.
- `Source()` returns a `PWSTR` you must free (`CoTaskMemFree`) — use util helpers.
