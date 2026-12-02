# Performance notes

## Release binary size (`target/release/vbrowser.exe`, fat LTO, strip, panic=abort)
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
  runs shorten them with `VBROWSER_LIFECYCLE=tick=1,suspend=4,discard=14,max=10` (debug / test-hook
  builds only).
