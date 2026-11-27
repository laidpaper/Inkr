# Pinned versions (P0, 2026-11-27)

| Crate | Pinned | Notes |
|---|---|---|
| `gpui` | `=0.2.2` (crates.io) | |
| `gpui-component` | `=0.5.1` | **Deviation from "use latest".** Latest is 0.11.0, but since 0.6.x gpui-component depends on `gpui-pre` (a fork published as `gpui-pre =0.3.x`, plus `gpui-base`) instead of crates.io `gpui`, and pins `windows ^0.58`. 0.5.1 is the last release on `gpui ^0.2.2`, matching the plan. Re-evaluate before P1 if a newer widget is needed (migrating means switching the app's `gpui` dependency to `gpui-pre`). |
| `webview2-com` | `=0.39.1` | depends on `windows 0.62` |
| `windows` | `=0.62.2` | same as webview2-com. Features: `Win32_Foundation`, `Win32_System_Com`, `Win32_UI_WindowsAndMessaging`. gpui pulls its own (older) `windows`; only the engine crate touches COM types, so the two never meet (the HWND crosses as `raw-window-handle`). |
| `raw-window-handle` | `=0.6.2` | |
| `tracing-subscriber` | `0.3` + `env-filter` | |
| Rust | 1.96.0 stable | |

Crate names in the workspace: `vbrowser-core`, `vbrowser-engine`, package `app` (binary `vbrowser`).
Edition 2021 (gpui-component 0.5.1 builds fine under it; not tried 2024).
