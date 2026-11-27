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
- Page pixels were not screenshot-verified: `PrintWindow` cannot capture the GPU-composited
  WebView2 child. Alignment is verified from logged rects vs. client size only.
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
