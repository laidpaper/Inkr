# 02 — Tech Stack

> Versions were checked on 2026-11-27. **Re-check before adding** (`cargo search <crate>` or
> crates.io). GPUI is pre-1.0 and breaks between versions — pin exact versions and record
> them in `notes/versions.md` during P0.

## Toolchain
- Rust stable 1.96+ (`rustup default stable`), target `x86_64-pc-windows-msvc`.
- Visual Studio Build Tools (MSVC + Windows SDK) — required by GPUI and `windows`.
- WebView2 Runtime (preinstalled on Windows 11).

## Dependencies

| Crate | Version (at time of writing) | Used in | Why |
|---|---|---|---|
| `gpui` | 0.2.2 (crates.io) | ui, app | UI framework. If gpui-component needs a git rev of Zed instead, follow gpui-component. |
| `gpui-component` | 0.5.x | ui, app | Ready-made widgets: **text Input** (GPUI has none built in), buttons, icons, popover, theme. Its `webview` module is a useful reference for child-HWND webviews. |
| `webview2-com` | 0.38/0.39 | engine | COM bindings + Rust closure-based event handler helpers for WebView2 (ADR-003). |
| `windows` | **exactly the version webview2-com depends on** | engine | Win32 types (`HWND`, `RECT`, `PCWSTR`, COM init). Mismatched versions = type errors. Check with `cargo tree -i windows`. |
| `raw-window-handle` | 0.6 | engine, app | Getting HWND from the GPUI `Window` (`HasWindowHandle`). |
| `futures` or `async-channel` | latest | app, engine | Engine → UI event channel. |
| `url` | 2.x | core | URL parsing in omnibox resolution. |
| `anyhow` / `thiserror` | latest | app / libs | Errors. |
| `tracing`, `tracing-subscriber`, `tracing-appender` | latest | all | Logging + timing spans; file log in `%LOCALAPPDATA%\VBrowser\logs`. |
| `dirs` | latest | app | `%LOCALAPPDATA%` paths. |
| `serde`, `serde_json` | latest | core, storage | Session/settings serialization. |
| `rusqlite` (feature `bundled`) | latest | storage (P5) | History/bookmarks DB. |
| `adblock` (Brave) | latest | engine/blocker (P6) | Network filter matching with EasyList/EasyPrivacy. |
| `blitz-*` | latest | reader (P9, optional) | Rust HTML/CSS renderer for reader mode. |

## Workspace `Cargo.toml` essentials

```toml
[workspace]
resolver = "2"
members = ["crates/*"]

[workspace.package]
edition = "2021"          # use "2024" only if gpui/gpui-component compile fine with it
version = "0.1.0"

[workspace.dependencies]
# pin exact versions here once P0 confirms they compile together
gpui = "=0.2.2"
# gpui-component = "=0.5.1"
# webview2-com = "=0.38.0"
# windows = { version = "=0.xx", features = [...] }

# GPUI is very slow in pure debug builds; optimize dependencies even in dev.
[profile.dev.package."*"]
opt-level = 2

[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
strip = true
panic = "abort"           # unwinding across COM callbacks is UB anyway

[profile.release-debug]   # for profiling: release speed + symbols
inherits = "release"
strip = false
debug = true
```

## `windows` crate features likely needed
`Win32_Foundation`, `Win32_System_Com`, `Win32_UI_WindowsAndMessaging`,
`Win32_UI_Input_KeyboardAndMouse` (for `GetKeyState` in accelerator handling),
`Win32_Graphics_Gdi` (maybe). Add only what compiles require.

## Reference code to read (not dependencies)
- `wry` source, `src/webview2/mod.rs` — production-quality WebView2 setup in Rust:
  environment creation, controller as child, event handlers, string helpers. Best reference
  for idiomatic `webview2-com` usage.
- `gpui-component` source, `src/webview.rs` — how a child webview is embedded in a GPUI
  element and kept in sync with layout bounds.
- Zed source (`crates/gpui/examples/`) — GPUI patterns: windows, actions, key bindings,
  `canvas`, `cx.spawn`.
- Microsoft WebView2 docs (learn.microsoft.com) — interface reference (`ICoreWebView2_N`
  numbering tells you which runtime version an API needs).
