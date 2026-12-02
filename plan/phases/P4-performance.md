# P4 — Performance & Memory

**Goal:** Hit the budgets in `00-vision.md`, with measurements to prove it. This is the phase
that makes the browser "lightweight" — engine memory is controlled by tab lifecycle.

## Tab lifecycle

```
            activate                     hidden > 30 s              hidden > 15 min
 (new) ──▶  Live(visible) ◀──────▶ Live(hidden) ──────────▶ Suspended ──────────▶ Discarded
                ▲                                            │ activate          │ activate
                └────────────────────────────────────────────┴───────────────────┘
                                                     (resume)        (recreate controller + navigate to url)
```
- **Live(hidden):** `put_IsVisible(false)` + `MemoryUsageTargetLevel = LOW` (ICoreWebView2_19).
- **Suspended:** `TrySuspend` (ICoreWebView2_3; requires invisible). Scripts paused, memory
  partially reclaimed. Resume on show (`Resume()` or just becoming visible).
- **Discarded:** controller `Close()`d. We keep `url`, `title`, `favicon`, scroll position (P5 can
  store it via script). Activation recreates the page.
- **Never suspend/discard:** tabs playing audio, tabs with active downloads (P7), pinned tabs
  (configurable), tabs the user marked "keep alive", tabs with unsaved form data is hard to
  detect — skip for now (note in backlog).

## Tasks

### 4.1 Measurement first
- [x] `scripts/measure-mem.ps1`: sums Working Set / Private Bytes for `vbrowser.exe` and its
      `msedgewebview2.exe` children (match by parent PID tree or by user data folder in the
      command line). Prints a table.
- [x] `tracing` spans: `startup` (main → first frame), `env_ready`, `first_navigation_complete`,
      `tab_switch`. Log durations at `info!`. _(As one `info` line each, `perf <name> ms=<n>`; `first_navigation_complete` became `first_page_load`, the load time of the first page, since "from main" mostly measured the script typing the URL.)_
- [x] Baseline numbers recorded in `plan/notes/perf.md` (1 tab, 10 tabs, 50 tabs) **before**
      optimizing.

### 4.2 Lazy tabs
- [x] Restored/background-opened tabs start as **Discarded** (metadata only) and create their
      controller on first activation. _(`BrowserState::open_discarded`; nothing restores tabs until P5, so only the test hook uses it. `lifecycle-smoke.ps1` checks that five of them create no page and no renderer, and that activating one loads exactly one.)_
- [x] "Open link in background tab" (Ctrl+click / middle-click) creates the page immediately but
      hidden (users expect it loaded) — configurable. _(Always immediate for now; the switch comes with settings in P8.)_

### 4.3 Lifecycle manager
- [ ] `core::lifecycle::plan(tabs, now, policy) -> Vec<(TabId, Transition)>` — pure function,
      unit tested with fake clocks.
- [x] GPUI timer (every 10 s, `cx.background_executor().timer`) runs the planner and applies
      transitions through `PageView::suspend` / `close`.
- [x] Policy in settings: suspend after N s hidden (default 30), discard after N min (default 15),
      max live tabs (default 10; LRU discard beyond that). _(`LifecyclePolicy`, defaults as listed; the settings page is P8.)_
- [x] UI: discarded/suspended tabs show slightly dimmed favicon.

### 4.4 Startup
- [x] Start WebView2 environment creation **in parallel** with first GPUI frame (kick off in
      `BrowserWindow::new`, don't await). _(Already so: creation is asynchronous. Starting it before GPUI initialises is a backlog item.)_
- [x] Avoid synchronous disk I/O before first frame (settings/session loaded async; show window
      first with skeleton tab). _(Nothing is read yet but the profile folder is created; revisit with P5.)_
- [x] Measure release build; check binary size; consider `opt-level = "s"` only if size budget
      fails (speed is priority). _(440 ms to the first frame, 90 % of it inside GPUI's platform setup; 12.3 MB. See `notes/perf.md`.)_

### 4.5 Environment tuning (measure each, keep only what helps)
- [x] `CoreWebView2EnvironmentOptions::AdditionalBrowserArguments` candidates, e.g.
      `--disable-background-networking`? `--renderer-process-limit=N`? Test impact on memory
      and site compatibility; document in perf notes. Don't ship flags that break sites. _(Two tried; neither changed memory; none shipped.)_
- [x] Disable WebView2 features we don't use via settings: `put_IsStatusBarEnabled(false)` (we
      may show our own link-hover status later), `AreDefaultScriptDialogsEnabled` stays true.

### 4.6 UI performance
- [x] Tab strip with 200 tabs renders at < 8 ms/frame (use `uniform_list`/virtualization if needed).
- [x] No per-frame allocations of favicons (decode once, cache `Arc<Image>`).
- [x] `put_Bounds` only when rect actually changes.

## Acceptance
- [x] `perf.md` shows before/after table; all budgets in `00-vision.md` met, or the gap is
      explained with a follow-up item. _(Startup is the one gap; follow-ups in `backlog.md`.)_
- [ ] 50 tabs restored at startup: window interactive < 300 ms; only active tab loads. _(Only the active tab loads: checked with restored-style tabs in `lifecycle-smoke.ps1`. The 300 ms is not met: 440 ms to the first frame, 90 % of it GPUI platform init. Nothing restores tabs until P5.)_
- [x] Leave 20 tabs idle 20 min → engine memory drops substantially (numbers in notes). _(Engine private memory 452 MB → 174 MB, one renderer left; `notes/perf.md`.)_
- [ ] Audio tab is never suspended (play music in a background tab for 20 min). _(Planner rule is unit-tested and a tone tab survived 25 s of one-second checks in `lifecycle-smoke.ps1`; the 20 minutes with real music are for you.)_
