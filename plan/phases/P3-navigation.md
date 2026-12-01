# P3 — Navigation & Interaction

**Goal:** Everything you touch every minute works: shortcuts even when the page has focus,
zoom, find in page, DevTools, fullscreen, print, tab drag-reorder, multiple windows.

**Read first:** `01-architecture.md` → "Keyboard shortcuts when the page has focus", "Airspace".

## Tasks

### 3.1 Accelerator interception
- [x] Register `ICoreWebView2Controller::AcceleratorKeyPressed` per page.
- [x] On `KEY_DOWN` / `SYSTEM_KEY_DOWN`: read virtual key + modifiers (`GetKeyState(VK_CONTROL/VK_SHIFT/VK_MENU)`),
      look up in `core::shortcuts` table. If matched: `put_Handled(true)`, emit
      `EngineEvent::Shortcut(key)`. Ignore auto-repeat for tab open/close (check
      `PhysicalKeyStatus.WasKeyDown`). _(Only commands the app must carry out are intercepted —
      `ShortcutKey::intercept_in_page`; reload/back/forward/zoom/find stay native. See
      `notes/P3-findings.md`.)_
- [x] App maps `Shortcut(key)` → dispatches the same GPUI action as the keymap
      (`window.dispatch_action(action.boxed_clone(), cx)`), so there is one code path.
- [ ] Ctrl+L from a focused page: focus moves to GPUI window and omnibox, text selected.
      _(The path is verified with F6, the same command, by `scripts/shortcut-smoke.ps1`; Ctrl
      combinations need a real keyboard.)_

### 3.2 Navigation commands
- [x] Back / Forward / Reload / Hard reload (`Reload` vs navigate with cache bypass — if no direct
      API, use `CallDevToolsProtocolMethod("Page.reload", {"ignoreCache":true})`), Stop.
      _(Verified by `scripts/p3-smoke.ps1` against a local server: only Ctrl+F5 sends `no-cache`.)_
- [ ] Middle-click on Back/Forward → open in new tab (optional). _(Skipped: see `notes/P3-findings.md`.)_
- [x] Mouse back/forward buttons (XButton1/2) on the page — WebView2 handles natively; verify.
      _(Back verified with a posted XButton1; the app handles the same buttons over the toolbar and tabs.)_

### 3.3 Zoom
- [x] Ctrl+= / Ctrl+- / Ctrl+0 and Ctrl+wheel → `controller.put_ZoomFactor` in steps
      [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0].
- [x] Listen to `ZoomFactorChanged` (Ctrl+wheel inside page) to keep state in sync.
- [x] Show zoom % badge in omnibox when ≠ 100% (click → reset). _(Verified by `scripts/p3-smoke.ps1`.)_
- [x] Per-site zoom persistence → P5 (leave a TODO). _(TODO in `crates/core/src/zoom.rs`.)_

### 3.4 Find in page
- [x] Find bar in GPUI **above the content area** (shrinks content; no overlay):
      input, match count "3/17", prev/next, close.
- [x] Prefer the native WebView2 Find API (`ICoreWebView2Find`/`ICoreWebView2_28`) if present in
      the pinned bindings + installed runtime; else fallback: inject JS using `window.find()`
      and a small highlighter script. Record which one in notes. _(Native API; no JavaScript fallback.)_
- [x] Enter = next, Shift+Enter = prev, Escape = close and return focus to page. _(Enter and Escape verified by `scripts/p3-smoke.ps1`; Shift+Enter needs a real keyboard.)_

### 3.5 DevTools, print, view source
- [x] F12 / Ctrl+Shift+I → `OpenDevToolsWindow()`. _(Built; opening the window was not tried, it appears on screen.)_
- [x] Ctrl+P → `ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER)` (ICoreWebView2_16). _(Print preview checked in a window capture.)_
- [x] Ctrl+U → open new tab with `view-source:` + url (verify WebView2 allows it). _(It does; checked in a window capture.)_

### 3.6 Fullscreen
- [x] F11: GPUI window fullscreen toggle (`window.toggle_fullscreen()`), hide tab strip/toolbar;
      content area fills window. Escape / F11 exits. _(Chrome hiding, Escape and F11 verified by `scripts/p3-smoke.ps1`; the window actually filling the screen is to be checked by hand.)_
- [x] Page-requested fullscreen (`FullscreenChanged(true)`, e.g. YouTube) → same mode, restore on exit. _(Verified with a local page; YouTube not tried.)_

### 3.7 Tab strip polish
- [x] Drag to reorder (not done in P1). _(Live reorder: the tab moves as the pointer passes; nothing is drawn under it.)_
- [x] When tabs overflow (minimum width 72), scroll the strip so the active tab is always visible, and keep a way to reach tabs off-screen (found in P1: with 20 tabs the new active tab is scrolled out of view).
- [x] Strip polish from P1 review: hide the separator next to a hovered tab; toolbar icon turns `text` on hover (spec §5). _(Hover looks are to be checked by eye.)_
- [x] Right-click tab context menu (popup window per ADR-004): Reload, Duplicate, Pin, Mute,
      Close, Close others, Close to the right, Reopen closed tab.
- [x] Pinned tabs: icon-only, left-most, not closable by Ctrl+W? (Chrome closes them; follow Chrome.)
- [x] Audio indicator: `IsDocumentPlayingAudio` + `IsDocumentPlayingAudioChanged`
      (ICoreWebView2_8); mute via `put_IsMuted`.
      _(All of 3.7 except the hover looks is exercised by `scripts/p3-smoke.ps1`.)_

### 3.8 Context menu on page
- [x] Keep WebView2 default context menu for M1. Hook `ContextMenuRequested` (ICoreWebView2_11)
      only to add "Open link in new tab" behavior that routes to our tab system (default
      action otherwise opens a new *window*). _(The new item and the background tab are verified by the smoke test, which picks the item without showing the menu; how the menu looks is to be checked by hand.)_

### 3.9 Multiple windows
- [x] Ctrl+N opens another `BrowserWindow` (own `EngineHost` parented to its HWND, same profile
      dir → same environment params; WebView2 shares the browser process automatically when
      user data folder + options match). _(Verified by `scripts/windows-smoke.ps1`.)_
- [x] Closing last window quits the app. _(Same script.)_

## Acceptance
- [ ] With the cursor in a page text field: Ctrl+T, Ctrl+W, Ctrl+L, Ctrl+Tab, F5, Alt+Left all
      work; normal typing/copy/paste in the page is unaffected (Ctrl+C/V/A/Z not intercepted).
      _(By hand: real key combinations. Unit tests check that C/V/A/Z are not in the table.)_
- [ ] Zoom keys + Ctrl+wheel stay in sync with the badge.
      _(Keys verified by the smoke test. Ctrl+wheel only with a posted message: try it by hand.)_
- [ ] Find in page highlights and steps through matches on a long article.
      _(Verified on a short local page; try a long one, where the view must scroll to the match.)_
- [ ] YouTube fullscreen enters and exits cleanly; F11 works.
      _(By hand. Verified with a local page, without resizing the window.)_
- [x] Two windows, tabs in each, no cross-talk of events. _(`scripts/windows-smoke.ps1`.)_

## Pitfalls
- Never intercept clipboard/editing shortcuts (Ctrl+C/X/V/A/Z/Y) — pages rely on them.
- `AcceleratorKeyPressed` fires for key-up too; only act on key-down.
- Context menu items that open new windows will bypass `NewWindowRequested` routing if you
  don't handle them — test "Open link in new window" behavior.
