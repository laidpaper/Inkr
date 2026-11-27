# 01 — Architecture

## High-level picture

```
┌──────────────────────────── vbrowser.exe (one process) ────────────────────────────┐
│                                                                                     │
│  GPUI main thread (Win32 message loop, STA COM)                                     │
│                                                                                     │
│  ┌──────────── app crate ─────────────┐        ┌────────── engine crate ──────────┐ │
│  │ BrowserWindow (GPUI view)          │ cmds   │ EngineHost (per profile)          │ │
│  │  ├─ TabStrip   (ui crate)          │ ─────▶ │  └─ ICoreWebView2Environment     │ │
│  │  ├─ Toolbar / Omnibox (ui crate)   │        │ PageView (per tab)               │ │
│  │  └─ ContentArea (canvas → bounds)  │ ◀───── │  ├─ ICoreWebView2Controller      │ │
│  │ BrowserState (core crate model)    │ events │  └─ ICoreWebView2 + handlers     │ │
│  └────────────────────────────────────┘ (chan) └──────────────────────────────────┘ │
│            │                                               │ child HWND             │
│            ▼                                               ▼                        │
│     storage crate (SQLite)                    msedgewebview2.exe processes          │
└─────────────────────────────────────────────────────────────────────────────────────┘
```

- GPUI owns the top-level window and draws all browser chrome.
- Each tab's page is a **WebView2 controller** whose child HWND is parented to the GPUI
  window's HWND and positioned exactly over the "content area" rectangle that GPUI lays out.
- Only the active tab's controller is visible; others are hidden → suspended → discarded.

## Cargo workspace layout

```
v-browser/
├─ Cargo.toml                 # [workspace], shared deps, profiles
├─ crates/
│  ├─ core/                   # Pure Rust domain model. NO gpui, NO windows deps.
│  │  └─ src/ lib.rs, tab.rs, state.rs, url_input.rs, events.rs
│  ├─ engine/                 # Web engine abstraction + WebView2 backend (all unsafe/COM lives here)
│  │  └─ src/ lib.rs (traits; re-exports core::EngineEvent), webview2/{mod.rs, host.rs, page.rs, handlers.rs, util.rs}
│  ├─ storage/                # SQLite: history, bookmarks, sessions, settings (from P5)
│  ├─ ui/                     # Reusable GPUI components: tab strip, toolbar, omnibox, theme
│  └─ app/                    # Binary `vbrowser`: wires everything, BrowserWindow, actions, keymap
├─ assets/                    # icons, fonts (if any)
├─ scripts/                   # measure-mem.ps1, etc.
└─ plan/                      # this plan
```

Dependency direction (no cycles): `app → ui, engine, storage, core` · `ui → core` ·
`engine → core` · `storage → core`. `core` depends on nothing project-internal.

Start P0 with just `app` + `engine` + `core`; add `ui` in P1, `storage` in P5,
`blocker` (or a module in engine) in P6.

## Core types (crate `core`)

```rust
pub struct TabId(u64);                 // monotonically increasing, never reused in a session

pub enum TabLifecycle { Live, Suspended, Discarded }   // see P4

pub struct Tab {
    pub id: TabId,
    pub url: String,
    pub title: String,
    pub favicon: Option<Arc<[u8]>>,    // PNG bytes
    pub loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub pinned: bool,
    pub lifecycle: TabLifecycle,
    pub last_active: Instant,
}

pub struct BrowserState {              // one per window
    pub tabs: Vec<Tab>,                // display order
    pub active: Option<TabId>,
    pub closed_stack: Vec<ClosedTab>,  // for Ctrl+Shift+T
}
```

`BrowserState` methods are pure and unit-tested: `open_tab`, `close_tab` (and which tab
becomes active next), `activate`, `move_tab`, `next/prev`, `apply(EngineEvent)`.

## Engine abstraction (crate `engine`)

Keep it small; it exists so the app never touches COM and so a second backend (Blitz
reader, other OS) is possible later.

`EngineEvent` is **defined in `core`** (`core/src/events.rs`) and re-exported by `engine`:
`BrowserState::apply(EngineEvent)` lives in `core`, and `engine` already depends on `core`, so
defining it in `engine` would make a cycle.

```rust
pub enum EngineEvent {                 // core::EngineEvent; engine → app, always tagged with TabId
    UrlChanged(String),
    TitleChanged(String),
    LoadingChanged { loading: bool, success: Option<bool>, http_status: Option<i32> },
    HistoryChanged { can_go_back: bool, can_go_forward: bool },
    FaviconChanged(Arc<[u8]>),
    NewWindowRequested { url: String, /* deferral handled inside engine */ },
    CloseRequested,                    // window.close()
    Shortcut(ShortcutKey),             // accelerator intercepted while page had focus
    FullscreenChanged(bool),
    ProcessFailed { kind: String },
    Failed(String),                    // engine could not start (e.g. WebView2 runtime missing)
    // later: DownloadStarting, PermissionRequested, ...
}

pub trait PageView {                   // one per live tab
    fn navigate(&self, url: &str);
    fn go_back(&self); fn go_forward(&self); fn reload(&self); fn stop(&self);
    fn set_bounds(&self, physical: RectI32);
    fn set_visible(&self, visible: bool);
    fn focus(&self);
    fn set_zoom(&self, factor: f64);
    fn suspend(&self);                 // P4
    fn execute_script(&self, js: &str);
    fn open_devtools(&self);
    fn close(&mut self);
}
```

`EngineHost::new(profile_dir, parent: RawWindowHandle, sender)` (get the handle with
`raw_window_handle::HasWindowHandle::window_handle(window)` — the trait method, because GPUI's
`Window` has an inherent `window_handle()` returning its own `AnyWindowHandle`) creates the shared
`ICoreWebView2Environment` (async) and `EngineHost::create_page(tab_id, url) -> PageHandle`
creates controllers (async). Until the async creation completes, the `PageHandle` queues
commands (navigate, bounds, visibility) and replays them once ready.

## Threading model (important)

- WebView2 is **STA COM**: every call and every event callback happens on the thread that
  created it. GPUI runs its Win32 message loop on the **main thread**, which also dispatches
  WebView2 callbacks. → Create all WebView2 objects on the GPUI main thread.
- COM interfaces are `!Send`. Engine internals use `Rc<RefCell<…>>`, **never** `Arc<Mutex>`.
- WebView2 callbacks do **not** have a GPUI `cx`. They push `(TabId, EngineEvent)` into an
  unbounded channel (`futures::channel::mpsc` or `async-channel`). The `BrowserWindow` holds
  a GPUI task (`cx.spawn`) that drains the channel and calls `this.update(cx, …)` +
  `cx.notify()`.
- Never block the main thread (no `wait_for_async_operation` style helpers in the app path —
  those pump messages re-entrantly; use the callback form).
- Heavy work (SQLite writes, ad-block list parsing, favicon decoding) goes to
  `cx.background_executor()` / a background thread and posts results back.

## Positioning the page (content area)

1. In `BrowserWindow::render`, the content area is a `canvas(...)` element (or a div with a
   bounds-reporting child) sized `flex_1`/`size_full`.
2. Its prepaint closure receives `Bounds<Pixels>` (logical, relative to window content).
3. Convert to physical: multiply by `window.scale_factor()` and round →
   `RECT { left, top, right, bottom }`.
4. If changed since last frame, call `active_page.set_bounds(rect)` (`put_Bounds` on the
   controller). Hidden tabs get bounds updated lazily when they become active.
5. On DPI change, also set the controller's rasterization scale (or leave
   `ShouldDetectMonitorScaleChanges = true`, the default) — verify in P0.

## The "airspace" problem

> **Prerequisite (found in P0):** GPUI's default DirectComposition rendering paints over child
> HWNDs, hiding the page entirely. The app sets `GPUI_DISABLE_DIRECT_COMPOSITION=1` before
> `Application::new()`. See `notes/P0-findings.md`.

A native child HWND is always drawn **above** GPUI content in its rectangle. Consequences:
- Nothing GPUI draws may overlap the content area while a page is visible
  (dropdowns, menus, toasts, modals).
- Strategy (see ADR-004):
  1. Layout: keep chrome (permission bars, download bar, find bar) *outside* the content
     rect — shrink the content area instead of overlaying it.
  2. Overlapping popups (omnibox suggestions, app menu): separate GPUI popup windows
     (`WindowKind::PopUp`) positioned in screen coordinates.
  3. Fallback if popup windows misbehave: on popup open, `CapturePreview` the page to a PNG,
     hide the WebView, draw the screenshot in GPUI under the popup, restore on close.
  4. Long-term option: WebView2 *visual hosting* (`ICoreWebView2CompositionController` +
     DirectComposition) so GPUI can composite over the page. Not before M4.

## Keyboard shortcuts when the page has focus

When focus is inside the WebView2 child HWND, GPUI never sees key events. Handle
`ICoreWebView2Controller::AcceleratorKeyPressed`:
- For keys in our shortcut table (Ctrl+T/W/L/Tab/Shift+Tab/Shift+T/1..9, F5, Ctrl+R,
  Alt+Left/Right, Ctrl+±/0, F11, F12, Ctrl+F) → `put_Handled(true)` and emit
  `EngineEvent::Shortcut`. App maps it to the same GPUI action the keymap uses.
- One shortcut table lives in `core` (`ShortcutKey` enum + parse) so GPUI keymap and engine
  interception never drift.

## Data flow examples

**Typing a URL:** Omnibox `on_submit` → `core::url_input::resolve(text, search_engine)` →
`Navigate(tab, url)` → `PageView::navigate` → engine fires `NavigationStarting`
(`LoadingChanged{loading:true}`), `SourceChanged` (`UrlChanged`), `DocumentTitleChanged`,
`NavigationCompleted` → channel → `BrowserState::apply` → `cx.notify()` → re-render.

**`target=_blank` link:** engine `NewWindowRequested` → take deferral, emit
`NewWindowRequested{url}` → app opens a new tab *after* the current one → engine either sets
`NewWindow` to the new webview (keeps `window.opener`) or cancels + navigates new tab (simpler;
P2 starts with the simple approach).

## Error handling & crashes
- Renderer crash (`ProcessFailed`) → tab shows a GPUI "This page crashed — Reload" state.
- Browser process crash → recreate the environment and reload all live tabs.
- WebView2 runtime missing → GPUI dialog with a button that opens the Evergreen bootstrapper
  download page (P8).
