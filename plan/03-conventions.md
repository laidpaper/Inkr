# 03 — Conventions

## General
- Keep `core` pure: no GPUI, no Windows types. If logic can be unit-tested without a window,
  it belongs in `core`.
- Small modules, explicit names. Prefer plain structs + functions over trait hierarchies;
  the only planned traits are the engine abstraction ones.
- `cargo fmt` and `cargo clippy --workspace --all-targets -- -D warnings` pass before every
  commit.

## Errors
- Libraries (`core`, `engine`, `storage`, `ui`): `thiserror` error enums.
- Binary (`app`): `anyhow::Result` with `.context("…")`.
- **No `unwrap()`/`expect()` in WebView2 callbacks or on user input.** With
  `panic = "abort"` a panic there kills the browser. Log and continue instead.
- `expect()` is allowed only for true invariants at startup, with a message explaining why.

## Unsafe & COM (engine crate only)
- All `unsafe` and all COM calls live in `crates/engine/src/webview2/`. Nothing outside the
  engine imports `windows` or `webview2_com`.
- Every `unsafe` block gets a `// SAFETY:` comment.
- Convert `HRESULT`/`windows::core::Error` into `EngineError` at the module boundary.
- Strings: centralize UTF-16 conversions (`PCWSTR` in, `PWSTR` out + `CoTaskMemFree`) in
  `webview2/util.rs`. Never leak `CoTaskMem` strings.
- Keep event-registration tokens (`EventRegistrationToken`) and remove handlers in `close()`.
- COM objects are `!Send`: use `Rc`, `RefCell`, `Weak`. Event handler closures capture
  `Weak` references to avoid reference cycles (a closure owning its controller leaks the tab).

## Logging & timing
- `tracing` everywhere. `info!` for lifecycle (tab created/closed/suspended), `debug!` for
  events, `warn!`/`error!` for failures.
- Wrap startup steps and tab switches in `tracing` spans so P4 can measure budgets.
- Debug builds log to console; release builds log to a rolling file.

## GPUI style
- One view (`impl Render`) per file in `ui`. Views receive data + callbacks; they don't know
  about the engine.
- Define all actions in one place (`app/src/actions.rs`) with `gpui::actions!`; keymap in
  `app/src/keymap.rs` built from the `core` shortcut table.
- Theme colors/sizes come from a single `Theme` struct (or gpui-component's theme). No magic
  colors inline.

## Testing
- `core`: unit tests for every `BrowserState` operation and `url_input::resolve`
  (table-driven).
- `storage`: tests against an in-memory SQLite DB.
- `engine`/`app`: manual test checklist per phase (in the phase file's "Acceptance" section).
- UI behavior can be smoke-tested **without touching the user's mouse or keyboard** with
  `scripts/ui-smoke.ps1` (window messages to the app's own window only). Never use `SetCursorPos`,
  `mouse_event` or `SendInput` on the user's machine.
  Run it before marking a phase done.

## Git
- `git init` in P0. Branch `main`. One commit per completed task (or small group of tasks).
- Conventional commits: `feat(engine): …`, `fix(ui): …`, `docs(plan): …`, `chore: …`.
- Commit plan updates (checkboxes, notes) together with the code they describe.

## Working with this plan (AI implementers)
- Read only the files you need: the current phase file, plus the architecture section it
  references.
- When the plan names an API that doesn't exist in the pinned crate version, search the
  crate source (`~/.cargo/registry/src/…`) or docs.rs, use the real API, and note the
  difference in `notes/`.
- If a task requires a design decision not covered here, write a short ADR in `decisions/`
  (copy the format of an existing one) before implementing.
