# P3 findings

## 3.1 Shortcuts while the page has focus (2026-12-01)

**Symptom (user report):** Ctrl shortcuts worked only sometimes; clicking somewhere "fixed" them.
**Cause:** a page is a separate child window; while it has Win32 focus GPUI never receives keys.
Clicking the toolbar/address bar returns focus to the app (`EngineHost::release_focus`). P2 made it
much easier to hit, because switching or closing a tab hands focus to the new tab's page.

**Fix:** each page registers `AcceleratorKeyPressed`; the engine looks the key up in the one
shortcut table (`ShortcutKey::from_key_press`), marks it handled and sends
`EngineEvent::Shortcut`; the app dispatches the same action the GPUI keymap would
(`keymap::action_for`).

**Deviation from the architecture doc:** it listed F5, Ctrl+R, Alt+Left/Right, zoom, F12 and Ctrl+F
among the keys to intercept. Only commands the *app* has to carry out are taken from the page (new/
close/reopen tab, address bar, tab switching, F11). Reload, hard reload, back, forward, zoom, find
and DevTools already work natively in the focused page, and intercepting them before the app
implements them would break them (and plain reload would lose Ctrl+F5's cache bypass). Add keys to
`intercept_in_page` as the app takes them over (3.3–3.5).

- Modifiers must match exactly, so AltGr (Ctrl+Alt) typing never triggers a Ctrl shortcut.
- Auto-repeat is swallowed but ignored for new/close/reopen tab and F11.
- Punctuation keys assume a US layout (`=`, `-`).

**Verified:** `scripts/shortcut-smoke.ps1` posts F6 to the web view's child window
(`Chrome_WidgetWin_1`): the engine forwards it, the address bar takes focus and typing navigates.
Unit tests cover the key matching (every table keystroke is producible from a key press) and that
everything intercepted has an action. `scripts/tabs-smoke.ps1` still passes (23 checks).
**Not verified:** Ctrl/Alt/Shift combinations (posted messages cannot hold modifiers), F11 (would
move the window onto a real screen), non-US keyboard layouts.

## 3.2 Navigation commands
- There is no hard-reload method; `CallDevToolsProtocolMethod("Page.reload", {"ignoreCache":true})`
  works (the request carries `Cache-Control: no-cache`).
- F5 / Ctrl+R now always reload. Only the toolbar button toggles Reload/Stop.
- Back, forward, reload and hard reload are still native in a focused page; the app's versions run
  when the chrome has focus.
- Middle-click on Back/Forward (optional) was skipped: WebView2 exposes no history entries, so it
  needs the DevTools protocol (`Page.getNavigationHistory`) plus a JSON parser.
- WebView2 handles the mouse's side buttons over a page; over the chrome GPUI reports them as
  `MouseButton::Navigate`.

## Testing shortcuts without real input
Posted messages cannot hold Ctrl/Alt/Shift, and scripts must not inject real input. Debug builds
therefore read keystrokes from the file named by `VBROWSER_TEST_COMMANDS`
(`crates/app/src/test_hook.rs`) and run them like page shortcuts. It covers what a command *does*,
not whether the real key combination arrives. Release builds do not contain it.

## 3.3 Zoom
- `put_ZoomFactor` sets the page's default zoom (kept across navigations). A zoom the user chose in
  the page (Ctrl+wheel) is reset by the next navigation, so on `ZoomFactorChanged` the app sets the
  same factor again, which adopts it. Chrome's wheel/key steps equal the plan's list.
- `ZoomFactorChanged` was only seen for user zooming, not for `put_ZoomFactor`; the app updates its
  own state when it zooms and does not rely on the event.
- Zoom keys are now taken from the page, so there is one code path. Zoom is per tab until P5.
- Verified: keys, badge click and persistence across navigation. A Ctrl+wheel *posted* to the page
  window lands zero, one or two steps from run to run (an artifact of posting it), so the script
  only checks that it zooms in and that the level stays; try real Ctrl+wheel by hand.

## Found while testing
- Ctrl+L while the address bar already had focus did not select its text (no focus event follows);
  `focus_and_select` now selects itself. The same path covers a window that was not in front.
- Two `Invalid window handle` errors are logged while the window closes (GPUI teardown; present in
  the P2 logs too). Not investigated.

## 3.4 Find in page
- Uses the **native** API: `ICoreWebView2_28::Find`, options from
  `ICoreWebView2Environment15::CreateFindOptions`, WebView2's own dialog suppressed (verified on
  runtime 158). The `window.find()` fallback was **not** written: the evergreen runtime has the API;
  on an older one the bar opens but finds nothing (a warning is logged).
- `ActiveMatchIndex` counts from 1; -1 means none.
- **Replacing a running search moves keyboard focus to the page** (only the second and later
  `Start`s; `FindNext` does not). It blurred the input after two typed characters. A page-focus
  event within 500 ms of a search, while the find input has focus, is answered by taking Win32 focus
  back and leaving GPUI focus alone. A real click on the page in that half second is bounced once.
- Clicking the bar's buttons must `prevent_default`, or the focusable root takes the input's focus.
- Shift+Enter is not bound by gpui-component's input; the bar binds it in its own key context.
- The bar belongs to one tab: switching, closing or navigating that tab closes it.

## 3.5 DevTools, print, view source
- WebView2 accepts `view-source:` navigations but reports the page's `Source` without the prefix;
  `BrowserState::apply` keeps the prefixed address for such a tab.
- Ctrl+U is taken from the page. F12, Ctrl+Shift+I and Ctrl+P work natively in a focused page, so
  they stay with it; the app's versions run when the chrome has focus.

## Looking at the window without input
`Capture` in `scripts/smoke-lib.ps1` uses `PrintWindow(PW_RENDERFULLCONTENT)`, which draws the
off-screen window, page included, into a PNG. It reads only.

## 3.6 Fullscreen
- Rules are in `vbrowser_core::Fullscreen` (two reasons: F11 and a page element); the window leaves
  fullscreen only when neither holds. A page's fullscreen ends when another tab becomes active;
  Ctrl+L and new tab leave fullscreen because they need the address bar.
- Escape in a focused page never reaches GPUI, so while fullscreen the active page is told to report
  it (`set_capture_escape`) and keep it. As the plan asks, Escape also leaves F11 fullscreen
  (Chrome keeps F11 until F11).
- Leaving a page's element fullscreen from the app uses `document.exitFullscreen()`.
- Driven (smoke) runs do not resize the window, so nothing covers the user's screen. The real
  `window.toggle_fullscreen()` is therefore not covered by the script.

## 3.7 Tab strip
- **Drag:** GPUI `on_drag` / `on_drag_move` with an empty drag view. The tab moves live to wherever
  the pointer is, so nothing has to be drawn over the page. The dragged tab becomes active. Pinned
  and unpinned tabs stay in their own groups.
- **Overflow:** a tracked horizontal scroll; the active tab is scrolled into view when it or the tab
  count changes; the mouse wheel reaches the others. 40 px of strip stay free for dragging the
  window. The *container* of the tabs blocks the drag region, not each tab: a blocking tab also
  hides the wheel from the scrolling container, and `block_mouse_except_scroll` would let the title
  bar's hit test see through.
- **Menu:** `ui::context_menu` in a `WindowKind::PopUp` window, placed from the window's real client
  origin (`EngineHost::client_origin`) and kept on its display. It closes on Escape, on a choice and
  when it loses activation. Differences from the spec: square corners and no shadow (GPUI's popup
  window is opaque with DirectComposition off).
- **Pinned tabs** follow Chrome: Ctrl+W, middle click and the menu close them; "Close others" and
  "to the right" spare them.
- **Audio:** `ICoreWebView2_8`. The speaker toggles mute; on a pinned tab it replaces the icon.
- The ADR-004 helper is `BrowserWindow::open_tab_menu`; make it generic when a second popup arrives.
- GPUI logs `window not found` / `file not found` at ERROR level when a popup window closes. It is
  harmless; the smoke check counts only the app's own errors.

## 3.8 Page context menu
- `ContextMenuRequested` (`ICoreWebView2_11`): on a link, WebView2's "Open link in new window" item
  (name `openLinkInNewWindow`), which only ever produced a tab, is replaced by "Open link in new
  tab", which opens in the background next to the current tab.
- Driven debug runs select the new item with `SetSelectedCommandId` + `Handled` instead of showing
  the menu.

## 3.9 Multiple windows
- Each window has its own `EngineHost`, event channel and tab model over the same user data folder;
  two environments with identical options in one process work.
- A new window is offset 32 px from the one it came from.
- GPUI quits only when no window at all is left, popups included, so the app also quits when the
  last *browser* window closes.
- Pages are now closed in `on_window_should_close`, while their parent window still exists.
- Ctrl+N is taken from the page.
