# P4 findings

## 4.2–4.3 Lifecycle
- `core::lifecycle::plan` is pure: suspend a live hidden tab after 30 s, discard after 15 min, and
  discard the least recently used when more than 10 tabs have a page. Never the active tab, one
  playing sound, loading, crashed, or pinned (policy). Tabs are stamped when they leave the front
  (`BrowserState::make_active`), which is what "hidden for" counts from.
- Engine: `TrySuspend` on a hidden page; `MemoryUsageTargetLevel` LOW whenever a page is hidden and
  NORMAL when shown. **Showing a suspended page makes WebView2 resume it by itself**, so the engine
  looks at `IsSuspended` *before* `SetIsVisible(true)` to tell the app (otherwise the tab stayed
  marked suspended and dimmed).
- Discarding closes the controller; the tab keeps address, title, icon, zoom and mute (they are
  re-applied to the new page). Back/forward history, scroll position and form state are lost; scroll
  and history belong to session restore (P5).
- Audio protection uses `IsDocumentPlayingAudio`; a tab that pauses its sound becomes eligible.
- Not done: "tabs the user marked keep alive" and detecting unsaved form data (backlog).

## Measuring and testing
- `scripts/perf-run.ps1` (memory and timings, release build with `--features test-hook`),
  `scripts/measure-mem.ps1` (snapshot of the app and the engine's processes), `scripts/ui-perf.ps1`
  (frame cost), `scripts/lifecycle-smoke.ps1` (debug build). Raw rows: `notes/perf-runs.md`.
- The `test-hook` cargo feature lets scripts drive a release build (keystrokes, `open <url>`,
  `restore <url>`, `VBROWSER_LIFECYCLE`, `VBROWSER_BROWSER_ARGS`). It is not part of a shipped build.
- Release builds write their log to `%LOCALAPPDATA%\VBrowser\logs`; the scripts read the new lines.
- `ui-smoke.ps1` now sets the window inactive itself: when the user is idle Windows hands the
  launched window the foreground, and the grey-circles check failed.
- "Working set" overstates shared memory and, for suspended pages, understates what they could free
  (see the table in `perf.md`): read it together with private bytes.
