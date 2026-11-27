# P0 Review — commit `495c385`

- **Reviewed:** 2026-11-27, against `plan/phases/P0-bootstrap-spike.md`
- **Verified by running:** `cargo fmt --all --check` ✅ · `cargo clippy --workspace --all-targets -- -D warnings` ✅ ·
  `cargo build` ✅ · `cargo test --workspace` ✅ (2 core geometry tests)
- **Not verified:** the app window was not opened during the review (popup/focus behavior,
  visual alignment, fractional DPI 125%/150%, multi-monitor drag).
- **Result:** no Critical/High findings. 2 Medium, 5 Low.

## How to work this file (implementer)
1. Fix findings in id order. P0R2 needs the user to look at the running app — ask them.
2. After each fix: `cargo build`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace`, then tick the checkbox and commit
   (`fix(engine): … (P0R4)` style).
3. Findings marked *deferrable* may instead be moved into the named later phase file as a task;
   tick them here with "→ moved to Px".
4. When all are ticked, continue with P1 (`plan/phases/P1-shell-ui.md`). Read
   `plan/notes/P1-prep.md` first — it records gpui-component 0.5.1 APIs already checked.

## Findings

| id | name | description | severity | solution |
|---|---|---|---|---|
| P0R1 | Event type can't live in `engine` | The plan has `core`'s `BrowserState::apply(EngineEvent)`, but `EngineEvent` is defined in `engine` (`crates/engine/src/lib.rs:12`), and `engine` depends on `core`. Following the plan in P1 would need `core` to depend on `engine`, which is a circular dependency. | Medium | Move `EngineEvent` to `crates/core/src/events.rs`, re-export from `engine` with `pub use vbrowser_core::EngineEvent`, and update `plan/01-architecture.md` ("Engine abstraction" section and the workspace layout) to match. |
| P0R2 | Manual checks not confirmed | Three P0 acceptance items are unticked (page shows below the top bar, alignment on resize/maximize, popup result) and `plan/README.md` shows P0 as 🟨. The popup result decides ADR-004 (menus / address-bar dropdown over the page, needed in P3 and P5). Alignment was only confirmed from logged numbers, never visually. | Medium | Ask the user to run `cargo run -p app` and report: (a) page visible under the top bar, (b) no gap/overlap after resize + maximize, (c) clicking "Popup": does it appear **above** the page, take clicks/keyboard, close on Esc and on click outside? Record answers in `plan/notes/P0-findings.md`, tick the boxes in the P0 file, set ADR-004 status to Accepted (popup windows) or switch to the screenshot fallback if the popup failed, then mark P0 ✅ in `plan/README.md`. |
| P0R3 | App debug logs filtered out | The log filter is `"…,app=debug"` (`crates/app/src/main.rs:17`), but the binary crate name is `vbrowser` (confirmed with `cargo metadata`), so log targets are `vbrowser::…` and the app's `debug!` lines never show. | Low | Change the default filter to `"info,vbrowser_engine=debug,vbrowser=debug"`. |
| P0R4 | Half-built page leaks on error | In `on_controller_ready` (`crates/engine/src/webview2/host.rs:204-264`), if any step after `CoreWebView2()` fails, `?` returns early: handlers already added are never removed and the controller is dropped without `Close()`. Same if the engine is dropped while a controller is still being created (`weak.upgrade()` at line 208 fails and the controller is just dropped). | Low | On every early-return path, remove registered handlers and call `controller.Close()` — e.g. a small guard struct that closes in `Drop` unless `keep()` is called once the page is stored. In the `upgrade()`-failed branch, call `Close()` on the controller before returning. *Deferrable → P2 task 2.1 (per-tab `PageHandle`)*. |
| P0R5 | Startup failures leave "Loading…" forever | If `create_engine` fails, or environment/controller creation fails inside a callback (`host.rs:136`, `host.rs:183`), it is only logged. The title stays "Loading…" with an empty content area — what a user without the WebView2 runtime would see. | Low | Add `EngineEvent::Failed(String)`; send it from the failing callbacks; when `create_engine` fails, store the error string in `BrowserWindow`. Render the message in the content area (GPUI text, WebView absent so no airspace issue). Polished runtime-missing dialog stays in P8. |
| P0R6 | Release build logs go nowhere | Release builds have no console (`windows_subsystem = "windows"`) and logging only goes to stdout, so release logs are lost. `plan/03-conventions.md` says release builds log to a rolling file. | Low | Add `tracing-appender` (daily rolling) writing to `%LOCALAPPDATA%\VBrowser\logs\vbrowser.log` when `cfg!(not(debug_assertions))`; keep the non-blocking writer guard alive for the whole `main`. *Deferrable → P4 task 4.1*. |
| P0R7 | Plan still shows the wrong HWND call | P0 task 0.4 and `plan/01-architecture.md` still say `window.window_handle()`, which doesn't compile in gpui 0.2.2 (GPUI's `Window` has its own inherent method of that name returning `AnyWindowHandle`). The code correctly calls the trait method. | Low | Update both docs to `raw_window_handle::HasWindowHandle::window_handle(window)` with a one-line note on why. |

## Checklist
- [x] P0R1 — `EngineEvent` moved to `core`, architecture doc updated
- [x] P0R2 — popup part done (Esc + click-outside confirmed, ADR-004 Accepted, findings updated); (a) page visible — it was NOT (DirectComposition hid it); fixed + verified by window capture, see findings; user then confirmed (2026-11-27): page visible, aligned on resize/maximize, popup still works; P0 marked ✅ in README
- [x] P0R3 — log filter fixed
- [x] P0R4 — controller cleanup on error paths (`Page` is now a drop guard; fixed in P0, not deferred)
- [x] P0R5 — startup failure shown in UI
- [x] P0R6 — release file logging (done in P0, not deferred; `tracing-appender`, daily file)
- [x] P0R7 — docs updated

## Checked and fine (no action)
- No `RefCell` borrow is held across a WebView2 call (`set_bounds`, environment and controller
  callbacks all release the borrow first).
- Engine objects stay on the GPUI main thread; `EngineHost` is `!Send` (`Rc`).
- Callbacks capture `Weak<RefCell<Shared>>` / channel senders only — no reference cycle.
- `set_bounds` dedups, so per-frame prepaint calls are cheap.
- The event-drain task exits when the window entity is dropped.
- `Cargo.lock` is committed; `target/` is ignored.
