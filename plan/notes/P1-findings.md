# P1 findings (2026-11-27)

## Built
- `core`: `EngineEvent` (UrlChanged, TitleChanged, LoadingChanged, HistoryChanged, PageFocused,
  Failed), `BrowserState::apply`, `shortcuts` table (`ShortcutKey`, `SHORTCUT_BINDINGS`),
  `url_input::{resolve, display_parts}`.
- `engine`: `EngineHost::{navigate, go_back, go_forward, reload, stop, release_focus}`; handlers for
  SourceChanged, NavigationStarting/Completed, HistoryChanged, DocumentTitleChanged and the
  controller's GotFocus. `Page` keeps a token list and removes every handler on drop.
- `ui`: `theme` (Paper/Ink `Palette`, metrics, type scale, `apply` onto gpui-component's theme),
  `icons` (Lucide SVGs + `Assets`), `tab_strip`, `toolbar`, `omnibox`.
- `app`: `actions`, `keymap` (built from the core table), `BrowserWindow` wired to all of it.

## Things that were not in the plan
- **gpui-component needs its `Root`** as the window's first layer (the `Input` calls
  `Root::read(window)`); wrapping happens in `main.rs`. Calling `Input::focus` from inside the
  `BrowserWindow` constructor panics because `Root` does not exist yet — initial focus is deferred
  with `cx.defer_in`.
- **`Input` has 12px side padding**; the omnibox cancels it with a `-12px` margin so edited text
  lines up with the idle text.
- **Select-all on focus** must happen on `InputEvent::Focus`; dispatching `SelectAll` right after
  `focus()` does not reach the input (the new text was appended to the old URL).
- WebView2 reports the title `about:blank` for the blank page; the app shows "New tab" for
  `NEW_TAB_URL` regardless of the reported title.
- "Segoe UI Variable" is not a family name GPUI can resolve (it logs and falls back); `SANS` is
  `"Segoe UI"` until Inter is bundled.
- `VBROWSER_THEME=dark|light` (dev override in `theme.rs`) checks both themes without touching the
  Windows setting.
- Icons: all but `info` and `circle-x` were taken from the SVGs already inline in
  `plan/design/mockup.html`; those two are the standard Lucide definitions. No download needed.

## Verified (by driving the real app: posted window messages to its own HWND, capturing only its
## window rectangle — screenshots in `plan/design/screenshots/`)
- Type `rust-lang.org` + Enter → loads; tab shows title (ellipsis), omnibox shows `rust-lang.org`
  (host full-strength, path dimmed), lock icon, window title updates.
- `gpui framework` → DuckDuckGo results; mid-load capture shows the tab spinner and Reload→Stop.
- Back works and enables Forward; new tab (+) → "New tab"; clicking tabs switches; × closes;
  middle-click closes; Escape restores the URL and blurs.
- Paper (light) and Ink (dark) both render; 6 tabs share the width with separators; 20 tabs hit
  the 72px minimum.

## Not verified / known gaps
- ~~Keyboard shortcuts through a real keyboard~~ — **user confirmed they work** (2026-11-27).
  An earlier attempt reported them not working; not reproduced. Most likely cause: the test
  instructions said to click the page first, and while the WebView2 child window has Win32 focus
  GPUI never sees keys (page-focused shortcuts are P3, task 3.1). Worth remembering when P3 starts:
  a user will hit exactly this. (Posted window messages can't set modifier state, so my own
  automated checks could only cover the table and that every binding constructs.)
- Live switching when the Windows light/dark setting changes (`observe_window_appearance` is wired).
- Display scale 125/150% (only 100% seen).
- Tab strip: with many tabs the active tab is not scrolled into view (added to P3 task 3.7); the
  separator beside a hovered tab is not hidden; toolbar icon does not brighten on hover.
- **Single shared page**: switching tabs navigates the one page to the tab's URL; tab history is
  not kept per tab and Back can cross tab switches. Fixed by P2.
- ~~With a dark theme the native Windows title bar stays light~~ — solved by the custom title bar (ADR-005, P1 task 1.8).
- The blank page is white in dark mode (WebView2 default background); a themed new-tab page comes
  later.
- ~~Fonts (PD.2) not done~~ — **done** after the user approved the download (see below).

## Fonts (PD.2), done 2026-11-27 after the user approved the download
- Source: the official `google/fonts` repo, `ofl/inter/Inter[opsz,wght].ttf` (876,576 B) and
  `ofl/newsreader/Newsreader[opsz,wght].ttf` (451,664 B), plus each family's `OFL.txt`
  (SIL OFL 1.1). Sizes matched GitHub's file listing; both are TrueType with an `fvar` table.
  Stored as `assets/fonts/{Inter,Newsreader}-Variable.ttf` and `*-OFL.txt`. Italics skipped.
- Loaded at startup by `ui::fonts::load` (`cx.text_system().add_fonts`); `theme::SANS = "Inter"`,
  `SERIF = "Newsreader"`.
- **Variable fonts work in GPUI/DirectWrite:** a temporary sample page showed visibly different
  400 / 500 / 700 weights for both families, so no static Regular/Medium fallback is needed.
- Binary size impact in `perf.md`.

## Custom title bar (ADR-005), done 2026-11-27
- `TitlebarOptions { appears_transparent: true }`; the 44px tab strip is the title bar;
  `ui::window_controls` (Minimize / Maximize-or-Restore / Close, 46px, Close hovers `danger`).
- **GPUI's Windows hit test** (`WM_NCHITTEST`) returns the *first registered* `WindowControlArea`
  whose hitbox is under the mouse, and `mouse_hit_test` includes every non-blocking hitbox down to
  the first `occlude()`. So: controls are *siblings* of the drag region (a parent registered first
  would win), and tabs and "+" call `.occlude()`.
- GPUI recomputes that hover/hit state per frame, so right after a mouse move the answer can be one
  step stale. Harmless for a person; my automated check settles (3 moves) before asking.
- **Verified** by asking the window itself (`SendMessage(WM_NCHITTEST)`) after posted mouse moves:
  tab and "+" → `HTCLIENT`; empty strip, gap between tab and "+", and the padding above tabs →
  `HTCAPTION`; Min/Max/Close → `HTMINBUTTON`/`HTMAXBUTTON`/`HTCLOSE`; the Restore button →
  `HTMAXBUTTON` when maximized. Light, dark and maximized captures in `plan/design/screenshots/`
  (`p1-titlebar-*`).
- **The first version did not work with a real mouse** (user report; reproduced). `WM_NCHITTEST`
  answers were right, but drag, double-click and the three buttons did nothing: the focusable root
  view makes GPUI call `prevent_default()` on the click, and GPUI then never passes non-client
  clicks to Windows. Fix: `occlude()` on the drag region and each window button. Resizing from the
  top edge also failed until a 4px blocking band (`RESIZE_BAND`) was added. See ADR-005.
- **Now verified with real input** (window made topmost, and each click guarded by "Windows says
  our window is under this point" before sending it): Maximize and Minimize and Close clicks, drag
  (3/3), double-click maximize (5/5), resize by right/bottom/left/top edge and bottom-right corner,
  "+" and tab clicks and the tab × close button.
- Harness lesson: GPUI refreshes hover/hit state per frame, so a script must move the cursor a few
  times (hand-like) before clicking, or results look flaky. Also: PowerShell aliases (`Move`) shadow
  script functions, and `` inside a non-raw Python string is a carriage return.
- **Still not verified:** the Windows 11 snap-layout popup when hovering Maximize; 125/150% scale.

## Window controls restyled as plain colored circles (2026-11-27, user request)
Replaced the Windows-style caption buttons with red/yellow/green circles (see the design spec),
first with hover glyphs inside, then plain on request. Findings:
- **A blocking hit box excludes everything below it from hover state**, including a parent used as
  a `group_hover` group. So each circle owns its own group and hover is per circle.
- Hover feedback without a glyph: the circle under the pointer darkens (`darker()`); an inactive
  window shows grey circles that regain their color on hover.
- `observe_window_activation` repaints the strip when the window gains or loses activation.

## Testing the UI without the user's mouse
- **Never inject real mouse or keyboard input** (`SetCursorPos`, `mouse_event`, `SendInput`) on the
  user's machine. In this session a game took the foreground and blocked `SetCursorPos` while my
  script's guard only checked the *intended* click point, so button events may have gone to
  wherever the cursor really was. The user does not want their mouse used.
- **`scripts/ui-smoke.ps1` is the replacement:** it posts messages to the app's own window handle
  only, with the window parked off-screen: `WM_MOUSEMOVE` (client messages), `WM_NCHITTEST`
  (answers read back), `WM_NCLBUTTONDOWN/UP` and `WM_NCLBUTTONDBLCLK` (what Windows sends for
  non-client clicks), `WM_ACTIVATE`, and `PrintWindow` for pixel checks. 15 checks, all passing.
  This path goes through GPUI's own non-client handling, so it would have caught the
  `prevent_default` bug without any real click.
- **Not provable this way (needs a real mouse):** dragging the window (it enters Windows' modal
  move loop), the Windows 11 snap-layout popup, cursor shapes, other display scales, modifier keys
  (GPUI reads Ctrl/Alt from the global key state). Other options for later: GPUI's `test-support`
  (`TestAppContext`/`VisualTestContext`) for view logic and keymaps with no OS involved, and
  `Window::dispatch_keystroke` in a dev-only hook.
