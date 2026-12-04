# Performance notes

## Release binary size (`target/release/inkr.exe`, fat LTO, strip, panic=abort)
| When | Bytes | MiB | Notes |
|---|---|---|---|
| End of P0 | 6,318,080 | 6.0 | one window + one WebView2 page, placeholder bar |
| After P1 + fonts | 12,079,104 | 11.5 | tab strip, toolbar, omnibox (gpui-component `Input`), Lucide SVG assets, Inter + Newsreader |

- **Fonts alone:** the two variable TTFs embedded with `include_bytes!` are 876,576 (Inter) +
  451,664 (Newsreader) = **1,328,240 bytes (~1.27 MiB)**, matching the 1–1.5 MB estimate in
  `PD.2`. The rest of the P0→P1 growth (~4.4 MiB) is GPUI/gpui-component code pulled in by the
  UI (text input, theme, SVG rendering) — not measured per-feature.
- Budget: the design spec treats 20 MB as the ceiling; we are at ~58% of it.
- Not measured yet (P4): startup time, memory, per-tab cost. Disabling GPUI's DirectComposition
  (needed for the page to be visible, see `P0-findings.md`) may affect compositing cost.

## Baseline before optimizing (P4.1, 2026-12-02)
Measured with `scripts/perf-run.ps1` (details and raw rows in `perf-runs.md`): release build with
`--features test-hook`, a quiet 16 GB machine, ordinary-sized local pages (≈190 KB of HTML, 1,200
paragraphs, a 200-row table, a 20,000-object array; one renderer of ≈ 60 MB each). Real sites weigh
more. Every tab is a live page at this point: there is no tab lifecycle yet.

| Metric (budget) | 1 tab | 10 tabs | 50 tabs | Verdict |
|---|---|---|---|---|
| Cold start → first frame (< 300 ms) | 437 ms | 420 ms | 430 ms | **over** |
| First page load, local (< 1 s) | 128 ms | 133 ms | 130 ms | ok (no network) |
| Our process working set (< 80 MB / < 150 MB) | 66 MB | 67 MB | 73 MB | ok |
| Engine working set (< 600 MB at 50 tabs) | 331 MB | 900 MB | **3,335 MB** | **over by 5×** |
| Engine private bytes | 176 MB | 480 MB | 1,734 MB | |
| Engine processes | 6 | 15 | 55 | |
| Tab switch, UI work (< 16 ms) | – | 6–8 ms | 5–14 ms | ok, tight at 50 |
| Tab switch, until the frame is drawn | – | 6–11 ms | 6–17 ms | ok, tight at 50 |
| Release binary (< 20 MB) | 12.3 MB (12,336,128 B) | | | ok |

- **Engine memory is the problem**: about 60 MB working set (≈ 30 MB private) per live tab, plus
  ≈ 270 MB of fixed processes (browser, GPU, utilities). 50 live tabs cannot fit the budget; only
  suspending/discarding background tabs (4.2, 4.3) can.
- **Startup** is ≈ 430 ms from `main` to the first frame, before any WebView2 work shows up
  (`env_ready` is 3 ms because creation is asynchronous). 4.4 looks at where it goes.
- "Working set" counts pages shared between processes in each of them, so engine totals are upper
  bounds; private bytes are the lower bound.
- The 1-tab and 10-tab rows were taken with the same settle time (25 s) as the 50-tab one.

### How the milestones are logged
Not `tracing` spans but one `info` line each, `perf <name> ms=<n>`: `startup` (main → first frame),
`env_ready` (host creation → environment ready), `first_page_load` / `page_load` (navigation
start → completed), `tab_switch_ui` (handling the switch) and `tab_switch_frame` (until the frame
that shows it). Lines are cheap and `perf-run.ps1` reads them back from the log file.

## After the lifecycle manager (P4.2–4.3, 2026-12-02)
Same runs, same pages, default policy (suspend after 30 s hidden, discard after 15 min, at most 10
pages), measured 60 s after the last tab opened.

| | Baseline | After | Budget |
|---|---|---|---|
| Engine working set, 10 tabs | 900 MB | **520 MB** (all 10 suspended except the front one) | – |
| Engine working set, 50 tabs | 3,335 MB | **360 MB** | < 600 MB ✓ |
| Engine private bytes, 50 tabs | 1,734 MB | 458 MB | |
| Engine processes, 50 tabs | 55 | 15 | |
| Our process working set, 50 tabs | 73 MB | 73 MB | < 150 MB ✓ |
| Tab switch UI work, 50 tabs | 5–14 ms | 2–13.5 ms | < 16 ms ✓ |
| Tab switch until the frame, 50 tabs | 6–17 ms | 3–26 ms | – |

- With 50 tabs open only 10 keep a page (the cap); the other 40 are discarded as soon as the next
  10-second check sees them. Each discard frees a whole renderer process (4 → 1 in
  `lifecycle-smoke.ps1`).
- **How to read the numbers:** suspending trims a renderer's *working set* to a few MB (10 suspended
  renderers: 66 MB), but their *private* memory stays (≈ 30 MB each, pages moved out of RAM, not
  freed). So for suspended tabs the working set shows how much RAM they hold, private how much
  they could take back. Discarding is what releases the private part too.
- Switching to a discarded tab creates a page: UI work 12–13 ms, but the frame that shows it comes
  ≈ 25 ms after the click, and the page itself needs its load time (≈ 130 ms for the test pages)
  before it is readable. That is the price of the memory; the plan's "< 100 ms visible page" holds
  only for live and suspended tabs.
- `MemoryUsageTargetLevel = LOW` for every hidden page is on from the start. It was not measured on
  its own; the 10-tab row above includes it.
- Policy values live in `core::LifecyclePolicy::default()` for now; settings come in P8. Scripted
  runs shorten them with `INKR_LIFECYCLE=tick=1,suspend=4,discard=14,max=10` (debug / test-hook
  builds only).

## Startup (P4.4)
Release build, warm disk cache, `scripts/perf-run.ps1`, three runs: 440–447 ms from `main` to the
first frame (budget 300 ms). Where it goes (stage lines in the log):

| Stage | At |
|---|---|
| `main` starts | 0 ms |
| GPUI platform ready (`Application::new()`: Direct3D 11 device on the NVIDIA GPU, DirectWrite) | ≈ 400 ms |
| fonts, theme, components, keymap | +5 ms |
| window opened, `BrowserWindow::new` (starts the WebView2 environment), first frame | +35–45 ms |

- **About 90 % of startup is inside GPUI before our first line runs**, mostly creating the Direct3D
  device (≈ 330 ms in the debug log: GPUI probes the first adapter, then creates the device) and
  DirectWrite (≈ 70 ms). Our own part is ≈ 40 ms. There is no switch for it in GPUI 0.2.2.
  **The 300 ms budget is not met; the gap is GPUI's platform init.** Follow-ups in the backlog
  (patch or fork GPUI's device creation; test another adapter; measure a cold start after a
  reboot, which will be slower).
- The WebView2 environment is created asynchronously from `BrowserWindow::new`
  (`env_ready` returns after 3 ms; the browser process starts in the background); the first
  controller is ready ≈ 240 ms after the first frame, the first (local) page loads in ≈ 130 ms.
  Starting the environment before `Application::new()` would overlap it with GPUI's 400 ms; not done
  (see backlog).
- Nothing reads the disk before the first frame except `create_dir_all` of the profile folder
  (fonts are embedded; no settings or session exist yet). Revisit with P5.
- Release binary: 12.3 MB (12,336,128 B at 4.1), `opt-level = 3` kept; size is not a problem.

## Engine flags (P4.5)
Ten live tabs, lifecycle off (`INKR_LIFECYCLE=suspend=100000,discard=100000,max=1000`),
40 s settle, release build, 15 engine processes each time:

| Extra browser arguments | Engine working set | Renderers' working set |
|---|---|---|
| none | 860.5 MB | 581.6 MB |
| `--disable-background-networking` | 864.7 MB | 584.3 MB |
| `--renderer-process-limit=4` (reached the engine; still 10 renderers) | 856.2 MB | 577.9 MB |
| none, repeated | 866.5 MB | 587.0 MB |

**No flag changes anything beyond the ±5 MB noise, so none is shipped.** Process-per-site was not
tried: it would share a renderer between same-site tabs, so one crash would take several tabs down.
`put_IsStatusBarEnabled(false)` is set (the page's link-hover bubble is off until the app draws its
own; backlog). `AreDefaultScriptDialogsEnabled` stays on.

## UI frame cost (P4.6)
`scripts/ui-perf.ps1`: N tabs without pages, about 20 s of tab switches and wheel scrolling over the
strip, frame = start of `render` to the paint of the content area (building, layout and painting
the strip and toolbar), release build:

| Tabs | Before (all built every frame) | After (only visible tabs built) |
|---|---|---|
| 1 | 0.50 ms mean, 1.6 worst | 0.49 / 1.8 |
| 50 | 2.11 / 3.5 | 1.09 / 2.2 |
| 200 | **7.45 / 11.8** | **1.13 / 2.3** |
| 500 | 18.3 / 27.0 | 1.19 / 2.0 |

- Frame cost grew by ≈ 37 µs per tab; at 200 tabs it was at the 8 ms budget and its worst frames
  over it. The strip now lays tabs out with fixed widths (`ui::tab_layout`, unit-tested) and builds
  only those in view plus two on each side, with empty spacers for the rest; scrolling to the
  active tab uses the same arithmetic instead of GPUI's child bounds.
- Favicons: decoded once into an `Arc<gpui::Image>` per tab, which GPUI caches by image; the strip
  only clones the `Arc`. The frame numbers above have no favicons (the tabs have no pages), so this
  is by construction rather than measured.
- `SetBounds` is skipped when the rectangle is the same as the last one (since P2).

## Twenty tabs idle for twenty minutes (P4 acceptance)
`scripts/perf-run.ps1 -Tabs 20 -IdleMinutes 20`, release build, default policy; one tab in front,
the other 19 hidden, nothing touched. Engine memory, sampled every five minutes:

| Time after opening | Engine working set | Engine private | Renderers | Processes |
|---|---|---|---|---|
| 20 s (just opened, all 20 live) | ≈ 1,500 MB (estimate: 331 MB for one tab + ≈ 63 MB per extra tab, from the 1- and 10-tab runs) | | 20 | |
| 5 min (the cap discarded 10; the other 9 suspended) | 388 MB | 452 MB | 10 | 15 |
| 10 min | 389 MB | 452 MB | 10 | 15 |
| 15 min (hidden tabs older than 15 min discarded) | **343 MB** | **177 MB** | **1** | 6 |
| 20 min | **341 MB** | **174 MB** | 1 | 6 |

- Suspending alone trims the working set but not the private memory; **discarding after 15 minutes
  is what drops private memory from 452 MB to 174 MB** and leaves one renderer.
- The first row was not sampled (the run was started with a 20 s settle and then sampled every five
  minutes); it is the straight-line figure from ≈ 63 MB per live tab plus ≈ 270 MB of fixed
  processes, so treat it as an estimate. The measured 20-tab figure with the lifecycle off is
  between the measured 10-tab (900 MB) and 50-tab (3,335 MB) baselines.
- Switching to a *discarded* tab (12–24 ms of UI work in that run, ≈ 40 ms until the frame) goes over
  the 16 ms budget for the worst cases: it has to create a page. Live and suspended tabs switch in
  2–13 ms.

## P6: content filtering overhead (2026-12-02)
`scripts/filter-perf.ps1` (release build with `test-hook`, hidden desktop): a local page with 300
uncached scripts, 11 timed loads per run, median load time.

| Run | Median | Min–max |
|---|---|---|
| no request looked at | 318 ms | 302–331 |
| every request matched, 80,000 generated rules | 323 ms | 313–332 |
| no request looked at, again | 328 ms | 306–333 |

Overhead against the mean of the two baselines: **0.0 %**, i.e. below the run-to-run noise (budget
< 5 %). The generated list compiled in 41 ms. Limits: the pages come from a single-threaded local
server, which dominates the load time, and the rules are generated, not EasyList. A heavy real site
with the real lists has not been measured.

### With uBlock's lists and scriptlets too (2026-12-03)
Same page, all four lists and the converted scriptlets, 29 loads: 330 ms without, 340 ms with,
336 ms without again: **2.2 %**.

### With EasyList and EasyPrivacy (2026-12-03)
Same local page (`INKR_PERF_LISTS` naming the downloaded lists; `INKR_PERF_LOADS` sets the count):

| Timed loads per run | Without | With | Without again | Overhead |
|---|---|---|---|---|
| 11 | 354 ms | 369 ms | 344 ms | 5.8 % |
| 29 | 335 ms | 344 ms | 332 ms | **3.1 %** |

The shorter run was over the 5 % budget, but its two baselines already differ by 3 %; the longer one
is within it. This page (300 tiny scripts from the same machine) is close to the worst case: about
35 µs per request.

A real site (`scripts/filters-real.ps1`, dailymail.co.uk home page, median of 5 loads after one
warm-up): 3,795 ms without filtering, 3,208 ms with, 3,990 ms without again (**17.6 % faster** with
blocking; single loads vary from 1.7 to 6.4 s).

## P8 final pass (2026-12-04)
Release build with `test-hook`, `perf-run.ps1` on the **hidden desktop**, 20 s settle (shorter than
the 30 s before tabs are suspended, so compare with the baseline above, not the lifecycle table).

| Metric (budget) | 1 tab | 10 tabs | Against P4 |
|---|---|---|---|
| Start → first frame (< 300 ms) | 485 ms | 439 ms | 437 / 420 ms: still over |
| First page load, local | 152 ms | 134 ms | 128 / 133 ms |
| Our process working set (< 80 / < 150 MB) | 74 MB | 74 MB | 66 / 67 MB |
| Engine working set | 321 MB | 905 MB | 331 / 900 MB |
| Tab switch, UI work (< 16 ms) | – | 4.2–6.9 ms | 6–8 ms |
| Release binary (< 20 MB) | 17.5 MB | | 12.3 MB: P5–P8 features and the static C runtime |

One run each. 50 tabs, idle memory and an audio tab were not repeated.
