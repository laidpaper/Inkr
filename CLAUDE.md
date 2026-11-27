# V-Browser

Fast, lightweight Windows browser. **UI:** GPUI + gpui-component. **Engine:** WebView2 via
`webview2-com`. **Language:** Rust (Cargo workspace in `crates/`).

## The plan is the source of truth
- Start every task by reading `plan/README.md` → find the current phase in the Status table →
  open that file in `plan/phases/`.
- **Before starting a phase, check `plan/reviews/`** for a review of the previous phase with
  unticked findings. Fix those first (each review file explains how).
- Work tasks top to bottom. After each task: `cargo build`, run the app if the task is visible,
  tick its checkbox `[x]` in the phase file, commit.
- When all acceptance items pass, mark the phase ✅ in `plan/README.md`.
- If the plan is wrong (API doesn't exist, crate changed), use the real API and record the
  difference in `plan/notes/`. For new design decisions, add an ADR in `plan/decisions/` first.
- Read `plan/01-architecture.md` and `plan/03-conventions.md` sections referenced by the phase
  file — not the whole plan every time.

## Hard rules (from plan/03-conventions.md)
- All `unsafe`, `windows` and `webview2_com` usage stays in `crates/engine/src/webview2/`.
  Every `unsafe` block has a `// SAFETY:` comment.
- WebView2 objects are created and used on the GPUI main thread only; use `Rc`/`RefCell`/`Weak`,
  never `Arc<Mutex>` around COM objects.
- Engine → UI communication only through the `TabEvent` channel; callbacks never touch GPUI.
- No `unwrap()`/`expect()` in WebView2 callbacks or on user input (`panic = "abort"` in release).
- `crates/core` has no GPUI/Windows dependencies and is unit-tested.
- Nothing GPUI draws may overlap the WebView content area (see ADR-004).

## Commands
```bash
cargo run -p app                 # run (debug; deps optimized via profile)
cargo build --release            # release build → target/release/vbrowser.exe
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

## Reference sources
- wry `src/webview2/mod.rs` — idiomatic webview2-com usage.
- gpui-component `src/webview.rs` — embedding a child webview in a GPUI element.
- Zed repo `crates/gpui/examples/` — GPUI patterns.
- Installed crate sources: `~/.cargo/registry/src/` — check real APIs of pinned versions there.
