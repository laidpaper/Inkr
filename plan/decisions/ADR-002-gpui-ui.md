# ADR-002: Use GPUI (+ gpui-component) for the browser UI

- **Status:** Accepted (2026-11-27)

## Context
The browser chrome must be instant (GPU-rendered, 60+ fps) and written in Rust.

## Decision
Use **GPUI** (Zed's UI framework) for all browser chrome, with **gpui-component** for widgets
GPUI lacks (notably text input), icons and theming.

## Consequences
- ✅ GPU-accelerated, fast startup, proven in Zed; Rust-native.
- ✅ gpui-component gives a text input, popovers, buttons and a theme system out of the box,
  and has a reference child-webview implementation.
- ❌ Pre-1.0: breaking changes between versions, sparse docs → pin exact versions, read Zed
  source and examples.
- ❌ Windows backend is newer than macOS; expect rough edges (popup windows, title bar).
- Versions of `gpui` and `gpui-component` must be chosen together (gpui-component dictates).
