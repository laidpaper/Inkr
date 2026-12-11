# P8 findings

## 8.1 Settings
- `decisions/ADR-012`. `INKR_THEME` (developer override) still wins over the chosen theme; scripts
  that test the theme leave it empty (`$script:theme = ""`).
- Filter lists are switched off by name; the engine cache is named after the lists in it, so a
  changed choice is compiled at the next start (an old `engine.dat` is left behind).
- The homepage is stored as an address (resolved like text in the address bar).

## 8.2 Snap layouts
- The maximize button already reports itself as such (`WindowControlArea::Max`), which is what
  Windows 11 needs to offer snap layouts. **Not checked:** it needs a real pointer.

## 8.3 Single instance and runtime
- Named pipe, one per profile data folder (`core::pipe_name`), first instance only; the sender
  allows the listener to take the foreground. A start made while the running browser is in the
  middle of quitting can be lost.
- Minimum runtime: major version 101 (`core::MINIMUM_RUNTIME`). Newer interfaces are used only
  after a cast succeeds. Not tried on a computer without, or with an old, runtime: the notice is
  checked with `INKR_RUNTIME=missing` (debug builds).

## 8.5 Packaging
- Icon from `scripts/make-icon.ps1`; icon and version info through `crates/app/build.rs`
  (`embed-resource`; the manifest is GPUI's).
- The C runtime is linked statically (`.cargo/config.toml`); before, the release build needed
  `VCRUNTIME140.dll`.
- `installer/inkr.iss` **compiles**: the hand-run Build workflow (`.github/workflows/build.yml`) has
  built `InkrSetup.exe` since 2026-12-04 and puts it on the `latest-build` release. It **has never
  been installed or run**. No WebView2 bootstrapper is chained (P9 9.4); not signed (skipped for
  now, 2026-12-10).
- The `latest-build` of 2026-12-04 was built from `327bf6d`, before the graphics-acceleration switch
  (`decisions/ADR-013`): run the Build workflow on master again before testing by hand.

## 8.6 Reliability
- A panic writes one report per process (`crashes\crash-<time>-<pid>.txt`, newest 20 kept). A
  crash that is not a Rust panic (an access violation in a library) leaves none.
- Logs: `inkr.log` and `inkr.1.log`, 5 MB each; processes of several profiles share them.

## Regression runs (2026-12-04)
- All smoke scripts pass on the P8 build. The first full round had one failure in `p6-smoke`
  ("blocked to begin with", passed on rerun) and five in `p7-smoke`, all caused by the script
  clicking the browser menu's last row, which is now "Settings"; fixed.
- `p5-smoke` and others have failed before by losing Enter on the hidden desktop (P7 findings).
- No manual regression of the earlier phases' acceptance lists was done.
