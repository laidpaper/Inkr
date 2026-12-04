# ADR-013: Graphics acceleration switch, chosen from the graphics card at first start

- **Status:** Accepted (2026-12-04, issue #4)

## Context
On a machine with Intel UHD Graphics 630 and two monitors, the main monitor sometimes froze when
Inkr started: everything around the window went black and a stale cursor stayed on that screen,
while the second monitor kept working. Win+Shift+S (which redraws every screen) cleared it.
Starting WebView2 with `--disable-gpu` avoided it. Drivers of Intel's 9th-generation graphics are
known for such freezes with Chromium-based apps (multiplane overlays; Panel Self Refresh on laptop
screens). Inkr cannot notice the freeze itself: Windows reports normal drawing while a monitor is
frozen.

## Decision
- **A setting, "Use graphics acceleration"** (Settings → Performance), stored as
  `Settings::graphics_acceleration: Option<bool>`. Off passes `--disable-gpu` to WebView2.
- **First value from the graphics card.** While the setting is `None` (a new profile, or the first
  start of a version with the setting), `app::graphics::init` lists the hardware adapters through
  DXGI (`engine::graphics_adapters`) and `core::acceleration_by_default` turns acceleration off if
  any of them is a known-problem Intel card (HD 5xx, UHD / HD / Iris 6xx), on otherwise. The
  result is saved, so the user's choice wins from then on. Any adapter counts: on laptops with two
  graphics cards the Intel one usually drives the screens.
- **Fallback during use.** WebView2 reports GPU process exits (`EngineEvent::GpuProcessExited`).
  Three within ten minutes (`core::GpuCrashWatch`; reports within 2 s count once, since every page
  hears the same exit) turn the setting off and show a notice bar.
- **Applied at start.** All of a profile's WebView2 processes share a data folder and must start
  with the same switches, so the value is read once per process (`graphics::at_start`) and the
  settings page says "Restart Inkr to apply" when the setting differs from it.
- **Mismatch with a running process.** A private window (its own process, same data folder)
  started after the setting changed would be refused by WebView2
  (`HRESULT_FROM_WIN32(ERROR_INVALID_STATE)`). The engine then starts once more with the other
  setting's switches (`EngineOptions::browser_arguments_if_busy`), matching the running process.

## Consequences
- Many UHD 6xx users never see the freeze and start with acceleration off (heavier video and
  scrolling) until they turn it on. A frozen screen is worse, so the default errs on the safe side.
- The list of problem cards is a guess from reports; widen or narrow it as reports come in.
- `--disable-gpu` is broad. If testing finds a narrower switch that prevents the freeze
  (`--disable-direct-composition-video-overlays`, `--disable-direct-composition`,
  `--disable-gpu-compositing`), change `core::NO_ACCELERATION_ARGUMENTS`.
- Not checked on Windows from the cloud session that wrote it: the DXGI listing, the retry on a
  mismatch, and the crash fallback.
