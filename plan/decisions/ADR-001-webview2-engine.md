# ADR-001: Use WebView2 as the web engine

- **Status:** Accepted (2026-11-27)

## Context
We want full web compatibility, a small download, and a fast UI on Windows, built in Rust.
Options considered: WebView2, CEF (Chromium Embedded Framework), Servo, Blitz, writing our own.

## Decision
Use **Microsoft WebView2** (Evergreen runtime) as the only engine for general browsing.

## Consequences
- ✅ Same compatibility as Edge/Chrome; Microsoft ships engine security updates through the
  runtime, so we never maintain Chromium.
- ✅ Our binary stays a few MB; the runtime is preinstalled on Windows 11.
- ✅ Rich API: request interception, profiles, suspend, downloads, permissions, DevTools.
- ❌ Windows-only. Other OSes would need another backend (kept possible via the engine trait).
- ❌ Per-tab memory roughly equals Edge's — "lightweight" must come from lifecycle management (P4).
- ❌ No control over engine internals; limited extension support.
- ❌ Native child HWND → airspace constraints (ADR-004).

## Rejected
- **CEF:** full control but ships 150 MB+ and we'd own Chromium updates.
- **Servo:** pure Rust but insufficient site compatibility; GPU-texture integration with GPUI is hard.
- **Blitz:** no JavaScript → unusable for the general web. Used for reader mode only (P10; numbered P9 until 2026-12-10).
- **Own engine:** multi-year effort.
