# 00 — Vision & Scope

## One-liner
A Windows browser whose **own** UI is instant and tiny (GPUI, Rust), wrapped around the
already-installed Chromium engine (WebView2), with aggressive tab memory management
and built-in privacy.

## Goals
1. **Instant UI.** Window visible and interactive in < 300 ms cold start. Tab switching,
   typing in the address bar and scrolling the tab strip never drop below 60 fps.
2. **Small footprint.** Installer/binary in the single-digit MB range (WebView2 runtime is
   shared with the OS). Our own process stays small; engine memory is kept down by
   suspending/discarding background tabs.
3. **Full web compatibility.** Every site that works in Edge works here (it's the same engine).
4. **Hackable.** Clean crate boundaries so features (ad-block, reader mode, AI sidebar,
   vertical tabs…) are easy to add.
5. **Privacy by default.** Built-in ad/tracker blocking, no telemetry of our own.

## Non-goals (for now)
- macOS / Linux support. (Architecture keeps the engine behind a trait so a WKWebView /
  WebKitGTK backend *could* be added later — but no work goes into it now.)
- Full Chrome-extension support. (WebView2 has limited extension support; revisit later.)
- Sync across devices.
- Writing or forking a rendering engine.

## Performance budgets
These are checked in P4 with real measurements. "Our process" = `vbrowser.exe` only;
"engine" = the `msedgewebview2.exe` process tree.

| Metric | Budget | How measured |
|---|---|---|
| Cold start → window painted | < 300 ms | `tracing` timestamp from `main()` to first frame |
| Cold start → first page painted (example.com) | < 1 s | `NavigationCompleted` timestamp |
| Our process RSS, idle, 1 tab | < 80 MB | Task Manager / `scripts/measure-mem.ps1` |
| Our process RSS, 50 tabs (mostly discarded) | < 150 MB | same |
| Engine RSS, 50 tabs open, 1 active | < 600 MB | same (sum of WebView2 tree) |
| Tab switch latency (live tab) | < 16 ms UI, < 100 ms visible page | tracing spans |
| Release binary size (stripped) | < 20 MB | file size |
| UI frame time during tab-strip interaction | < 8 ms | GPUI frame timing / tracing |

## Target user experience (M1)
- Single window, tab strip on top, toolbar (back, forward, reload, address bar, menu).
- Ctrl+T / Ctrl+W / Ctrl+L / Ctrl+Tab / Ctrl+Shift+T / F5 / Alt+←/→ work even when the
  page has focus.
- Typing in the address bar: URL → navigate; otherwise → search with default engine.
- Links with `target=_blank` open as new tabs.
