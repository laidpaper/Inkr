# P0 — Bootstrap & Technical Spike

**Goal:** Prove the risky integration works before building anything on top of it:
a GPUI window with **one WebView2 page embedded as a child**, resizing correctly, with
events flowing back into GPUI.

**Why first:** Everything else depends on GPUI + WebView2 cooperating (HWND access, COM
init, message loop, DPI). If something here fails, we change the plan now, not in P4.

**Read first:** `01-architecture.md` → "Threading model", "Positioning the page".

## Tasks

### 0.1 Repo & workspace
- [x] `git init`, add `.gitignore` (`/target`, `*.log`, `.vs/`).
- [x] Create workspace `Cargo.toml` per `02-tech-stack.md` (profiles included).
- [x] Create crates: `crates/core` (lib), `crates/engine` (lib), `crates/app` (bin named `vbrowser`).
- [x] `app/src/main.rs`: `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`.
- [x] `tracing-subscriber` initialized in `main` (console in debug).

### 0.2 Pin compatible versions
- [x] Add `gpui-component` and let it decide the `gpui` version: check its `Cargo.toml` — if
      it depends on gpui from crates.io, use that exact version; if from a Zed git rev, use
      the same git rev for `gpui`.
- [x] Add `webview2-com`; run `cargo tree -i windows` and add `windows` at **the same
      version** webview2-com uses.
- [x] `cargo build` succeeds. Record exact versions in `plan/notes/versions.md` and pin them
      with `=` in `[workspace.dependencies]`.

### 0.3 Empty GPUI window
- [x] `gpui::Application::new().run(|cx| { cx.open_window(WindowOptions { … }, |window, cx| cx.new(|cx| BrowserWindow::new(window, cx))) })`.
- [x] Call gpui-component's init (`gpui_component::init(cx)` or equivalent) if required.
- [x] `BrowserWindow` renders a 40px top bar (placeholder) and a content area below.
- [x] Window title "V-Browser", default size 1280×800, min size 480×320.

### 0.4 Get the HWND
- [x] In `BrowserWindow::new`, obtain `raw_window_handle::HasWindowHandle` from `window`
      (`raw_window_handle::HasWindowHandle::window_handle(window)` — call the trait method
      explicitly; GPUI's `Window` has an inherent `window_handle()` returning `AnyWindowHandle`), match `RawWindowHandle::Win32(h)` → `HWND(h.hwnd.get() as _)`.
      (gpui-component's webview docs use exactly this path.)
- [x] Log the HWND. If GPUI's `Window` does not implement `HasWindowHandle` in the pinned
      version, find the equivalent (search gpui source for `HasWindowHandle`) and note it.

### 0.5 COM init check
- [x] Before creating WebView2, call `CoInitializeEx(None, COINIT_APARTMENTTHREADED)`.
      Accept `S_OK`, `S_FALSE` (already initialized) and log `RPC_E_CHANGED_MODE` as an error
      (means GPUI initialized MTA — then WebView2 must live on a dedicated STA thread; stop and
      write an ADR).

### 0.6 Single WebView2 page (engine crate)
- [x] `engine::webview2::host::EngineHost::new(user_data_dir, hwnd, sender)`:
      `CreateCoreWebView2EnvironmentWithOptions(None, user_data_dir, options, handler)` using
      the **callback** form (`CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|hr, env| …))`).
      User data dir: `%LOCALAPPDATA%\VBrowser\Profiles\Default\WebView2`.
- [x] On environment ready: `env.CreateCoreWebView2Controller(hwnd, controller_handler)`.
- [x] On controller ready: `put_Bounds`, `put_IsVisible(true)`, get `CoreWebView2`,
      `Navigate("https://example.com")`.
- [x] Use wry's `src/webview2/mod.rs` as the reference for exact call shapes and string helpers.

### 0.7 Bounds sync
- [x] Content area = `canvas` element filling remaining space. In prepaint, compute physical
      rect = logical bounds × `window.scale_factor()`; if changed, call `put_Bounds`.
- [x] Resize the window → page follows with no gap/overlap. Maximize/restore works.
- [ ] Drag window between monitors with different scale (if available) → still aligned.  <!-- not tested: both monitors are 2560x1440 at the same scale -->

### 0.8 Events → GPUI
- [x] Register `DocumentTitleChanged` and `NavigationCompleted` handlers. In the closure, send
      `EngineEvent::TitleChanged(..)` into an unbounded channel.
- [x] `BrowserWindow` spawns a task (`cx.spawn`) draining the channel and updating a `title`
      field + `cx.notify()`. Top bar shows the page title.
- [x] Confirm callbacks fire (they require the message loop GPUI is already running).

### 0.9 Airspace spike (popup window)
- [x] Add a temporary button in the top bar that opens a small GPUI window with
      `WindowKind::PopUp` (no titlebar) positioned so it overlaps the page area.
- [x] Verify: it appears **above** the WebView, takes focus/clicks, closes on Escape / click
      outside. Record result in notes — this decides ADR-004's primary strategy.

### 0.10 Write findings
- [x] `plan/notes/P0-findings.md`: what worked, exact API names used, any deviations, open
      risks. Update `01-architecture.md` if anything differs.

## Acceptance
- [x] `cargo run -p app` opens a window showing example.com below a GPUI top bar.
- [x] Top bar displays "Example Domain" (title from WebView2 event).
- [x] Resizing / maximizing keeps the page exactly aligned (no gaps, no overflow onto top bar).
- [x] `cargo build --release` produces `vbrowser.exe`; note its size in findings.
- [x] Popup-over-webview result recorded.

## Pitfalls
- Debug builds of GPUI are slow — the `[profile.dev.package."*"] opt-level = 2` setting matters.
- `put_Bounds` takes **physical pixels relative to the parent client area**; GPUI bounds are
  logical. Forgetting the scale factor → page offset on high-DPI screens.
- Don't call any blocking "wait for async" helper on the main thread inside GPUI.
- Keep the `ICoreWebView2Controller` alive (store it) — dropping it closes the page.
