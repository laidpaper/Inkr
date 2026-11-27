# P0 findings

## What worked
- GPUI window + WebView2 child controller + events back into GPUI all work in one process on the
  GPUI main thread. Log from a debug run: HWND obtained → COM ready → environment ready →
  controller ready → `Navigate` → `DocumentTitleChanged("Example Domain")` →
  `NavigationCompleted(success)`. Top bar renders the title.
- **COM:** GPUI 0.2.2 calls `OleInitialize` on its main thread (STA), so
  `CoInitializeEx(COINIT_APARTMENTTHREADED)` returns `S_FALSE`. No dedicated STA thread needed;
  no ADR required.
- **Callbacks fire** on GPUI's message loop; no extra pumping needed. The callback (non-blocking)
  forms `CreateCoreWebView2EnvironmentCompletedHandler::create` /
  `CreateCoreWebView2ControllerCompletedHandler::create` work as in wry.
- **Bounds:** the `canvas` prepaint closure gets logical window-relative bounds;
  `RectI32::from_logical` (core, unit-tested) rounds *edges* to physical px. Logged rects at
  1280×800 client, 884×561 (resized) and 2560×1369 (maximized) were exactly
  `(0, 40, clientW, clientH)` — i.e. flush with the 40px top bar and the client edges.
  `set_bounds` dedups and queues the last value until the controller exists.

## API names actually used
- gpui 0.2.2: `Application::new().run`, `cx.open_window`, `WindowOptions { window_bounds,
  titlebar, window_min_size, kind, is_movable, is_resizable }`, `canvas(prepaint, paint)`,
  `window.scale_factor()`, `cx.spawn(async move |this, cx| ..)` with `WeakEntity::update`,
  `cx.observe_window_activation`, `window.remove_window()`.
- HWND: `raw_window_handle::HasWindowHandle::window_handle(window)` → `RawWindowHandle::Win32`.
  **Gotcha:** `Window` has an *inherent* `window_handle()` returning GPUI's `AnyWindowHandle`, so
  `window.window_handle()` does not compile as the plan wrote it — call the trait method
  explicitly.
- webview2-com 0.39.1 / windows 0.62: `CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(),
  &HSTRING, &ICoreWebView2EnvironmentOptions::from(CoreWebView2EnvironmentOptions::default()),
  &handler)`, `controller.SetBounds(RECT)`, `SetIsVisible`, `CoreWebView2()`,
  `webview.Navigate(&HSTRING)`, `add_DocumentTitleChanged(&h, &mut i64)`,
  `args.IsSuccess(&mut windows::core::BOOL)`, `take_pwstr`. Tokens are plain `i64`
  (`EventRegistrationToken`-style), removed with `remove_*` in `Shared::drop`.
- `gpui-component 0.5.1`: `gpui_component::init(cx)` + `ActiveTheme::theme()` colors
  (`background`, `foreground`, `border`, `popover`, …) were enough; no `Root` or assets needed yet.

## Deviations from the plan
- gpui-component pinned to 0.5.1, not latest (see `versions.md`).
- Crate package names are `vbrowser-core` / `vbrowser-engine` (workspace path deps).
- `EngineEvent` is untagged in P0 (single page); tag with `TabId` in P2.
- `EngineHost` is `Clone` (shared `Rc<RefCell<Shared>>`) so the canvas prepaint closure can own a
  handle.

## Not verified / open risks
- **Airspace popup (0.9): implemented, not verified.** A fullscreen game was in front of the
  desktop, so an automated attempt could not focus or screenshot the window. Needs a manual run:
  click "Popup" → does the borderless window appear *above* the page, take clicks/focus, and close
  on Esc / click outside? Result decides ADR-004's primary strategy.
- ~~Page pixels were not screenshot-verified~~ — superseded: see "The page was invisible" below.
- Multi-monitor / mixed-DPI drag not tested (single monitor).
- Window-level `Popup` placement uses `window.bounds().origin` plus a fixed offset; titlebar offset
  unaccounted for (fine for a spike).

## Release build
`cargo build --release` (fat LTO, strip, panic=abort): **6,318,080 bytes (~6.0 MiB)** `target/release/vbrowser.exe`, 7m29s cold build.

## Review fixes (P0R1, R3–R7)
- Startup failures now reach the UI (`EngineEvent::Failed`). Seen for real once: relaunching right
  after a force-killed run gave `0x800700AA` "resource in use" from `CreateCoreWebView2Controller`
  because the previous run's `msedgewebview2.exe` browser process (same user-data dir) was still
  shutting down (~10 s). Normal window close releases it; a hard kill doesn't. Worth remembering
  for P2: close controllers explicitly on shutdown, and the P8 "runtime/profile in use" message
  should say what to do.
- Not exercised at runtime: the `create_engine` failure branch and release-build file logging
  (compile-checked only).

## Popup spike — investigation (2026-11-27)
User ran the app and sent a screenshot of the popup: a white window the size of the whole screen
(~1530×860) with the label centered. So the popup *does* appear as a separate window with
the expected content, but the size looked wrong.
- Could not reproduce. Driving the app without any real input (startup timer, then posted
  `WM_LBUTTONDOWN/UP` to the app's own HWND) the popup window is **376×169 px** (360×160 client
  + border), both with the main window normal and maximized; GPUI reports `scale=1.0`,
  viewport 360×160. Machine has two 2560×1440 monitors.
- GPUI 0.2.2 (Windows) applies popup bounds with `SetWindowPlacement`, but silently falls back to
  `display.default_bounds()` (a large default window) if `display.check_given_bounds` fails: it
  scales the bounds' centre by the *primary* display's scale and requires `MonitorFromPoint` to hit
  that same display (`platform/windows/display.rs:147`). Mixed-DPI or secondary-monitor placement
  is the likely trigger. Untested.
- **Position bug when maximized:** `window.bounds()` returns the restored (normal) rect, so a popup
  positioned from it lands in the wrong place (measured popup at (192,169) while the window was
  maximized, vs. (832,478) when normal). For P3/P5, position popups from the real HWND screen rect,
  not `window.bounds()`, and pass `WindowOptions.display_id` (the main window's display).
- Still unanswered: does the popup sit above the page, take clicks/keys, and close on Esc /
  click-outside? (Opening it via the fallback size covered the screen, which at least shows it
  draws above everything.)

## Popup spike — user result (2026-11-27)
Popup was **not** full screen (the earlier screenshot was a crop). **Esc closes it and
click-outside closes it** — confirmed by the user. ADR-004 set to Accepted (popup windows).

## The page was invisible (found 2026-11-27, user asked "where is example.com")
**P0 acceptance was actually failing:** every WebView2 call succeeded and the title event arrived,
but the page area was blank white. Cause: GPUI 0.2.2 on Windows creates its window with
`WS_EX_NOREDIRECTIONBITMAP` and renders through a **DirectComposition** swap chain by default; that
visual covers child HWNDs, so the WebView2 child is hidden. (My earlier "PrintWindow can't capture
WebView2" explanation was wrong.)
- Verified by capturing only the app's own window rect (made topmost, no input): default → white
  page area; `GPUI_DISABLE_DIRECT_COMPOSITION=1` → example.com renders flush under the 40px top bar.
- **Fix:** `main()` sets `GPUI_DISABLE_DIRECT_COMPOSITION=1` (if unset) before `Application::new()`
  reads it (`platform/windows/platform.rs:138`). With it GPUI uses a plain HWND swap chain and the
  window has a normal redirection bitmap.
- Consequences to watch: possible loss of window transparency/some compositing perf (not measured;
  check in P4); it also rules out the "visual hosting" long-term option in ADR-004 unless revisited.
- The popup spike was verified by the user *before* this fix (with DirectComposition on). Popups
  are separate top-level windows, so they should still be unaffected, but re-check once.

## Sign-off (2026-11-27)
After the DirectComposition fix the user confirmed: example.com visible under the top bar, page stays
aligned on resize/maximize, popup still opens and closes (Esc / click outside). Only the
mixed-DPI multi-monitor drag (task 0.7, third box) remains untested — both monitors here are
2560×1440 at the same scale. P0 ✅.
