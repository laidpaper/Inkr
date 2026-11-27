# ADR-003: Use `webview2-com` directly instead of `wry`

- **Status:** Accepted (2026-11-27)

## Context
`wry` is a cross-platform webview wrapper (used by Tauri, and by gpui-component's webview).
`webview2-com` is the lower-level Rust binding to the WebView2 COM API that wry itself uses.

## Decision
Use **`webview2-com`** in the `engine` crate. Use wry's source as a reference only.

## Consequences
- ✅ Full access to every `ICoreWebView2_N` API we need: `TrySuspend`, `MemoryUsageTargetLevel`,
  `WebResourceRequested` (ad-block), `AcceleratorKeyPressed`, `DownloadStarting`,
  `PermissionRequested`, profiles, InPrivate, favicons, find, print.
- ✅ No cross-platform abstraction cost or lowest-common-denominator API.
- ❌ More `unsafe`/COM code to write — contained in `crates/engine/src/webview2/` (see conventions).
- ❌ Windows-only (consistent with ADR-001).

## Revisit if
We decide to support macOS/Linux — then consider wry (or per-OS backends) behind the same
`PageView` trait.
