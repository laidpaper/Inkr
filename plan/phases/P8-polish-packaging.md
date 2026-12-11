# P8 — Settings, Polish, Packaging

**Goal:** Ship-quality: settings page, custom title bar, runtime checks, installer, default
browser registration, crash/log handling.

## Tasks

### 8.1 Settings
- [x] Settings stored as JSON in `kv` (per profile) + typed `core::settings::Settings` with
      defaults and serde.
- [x] GPUI internal settings page (Ctrl+,): General (startup behavior, default search engine,
      homepage), Appearance (theme light/dark/system, tab strip position — vertical tabs is a
      backlog item), Privacy (ad-block on/off, filter lists, tracking params, clear data),
      Performance (suspend/discard timers, max live tabs), Downloads (folder, ask).
- [x] Changes apply live where possible.
      _Filter lists apply at the next start; the rest at once (`decisions/ADR-012`)._

### 8.2 Custom title bar
> **Moved to P1 (task 1.8) by ADR-005.** Only the nice-to-have below stays here.
- [x] _(done in P1 task 1.8)_ Tabs drawn in the title bar area (like Chrome/Edge): GPUI `TitlebarOptions { appears_transparent: true, .. }`
      and our own min/max/close buttons; dragging empty tab-strip area moves the window;
      double-click maximizes. Check how Zed implements its Windows title bar (window controls,
      `WindowControlArea` / hit-testing) and follow that.
- [ ] Snap layouts hover on maximize button (Windows 11) — nice-to-have.

### 8.3 Runtime checks
- [x] On startup: `GetAvailableCoreWebView2BrowserVersionString`. If missing → GPUI dialog with
      "Install WebView2 Runtime" opening Microsoft's Evergreen bootstrapper page in the default
      browser (`ShellExecuteW`). Also enforce a minimum runtime version for APIs we use
      (record the minimum in notes; check `ICoreWebView2_N` casts gracefully).
- [x] Single-instance: second launch forwards its URL args to the running instance (named pipe
      or `WM_COPYDATA`) and opens a new tab.

### 8.4 Default browser
- [ ] Register as a browser: ProgID `InkrHTML`, `Capabilities` (URL associations http/https,
      file associations .html/.htm/.pdf?), `RegisteredApplications` — done by the installer
      (HKCU for per-user install).
- [x] "Make default" button opens Windows Default Apps settings
      (`ms-settings:defaultapps`), since apps can't set it silently on Windows 10/11.
- [x] Handle command line: `inkr.exe <url>` opens URL.

### 8.5 Packaging
- [x] App icon (`.ico`) embedded via `winres`/`embed-resource` build script + version info.
- [ ] Installer: Inno Setup or WiX (`cargo-wix`). Per-user install to
      `%LOCALAPPDATA%\Programs\Inkr` (no admin needed). Start menu shortcut, uninstaller,
      registry entries from 8.4.
- [ ] ~~Optional: chain WebView2 Evergreen bootstrapper in installer if runtime missing.~~ → moved to P9 task 9.4.
- [ ] ~~Code signing~~ → skipped for now (2026-12-10, user's choice); in `backlog.md`. SmartScreen warns.

### 8.6 Reliability
- [x] Panic hook writes a crash log (`%LOCALAPPDATA%\Inkr\crashes\`) before abort.
- [x] Rolling log files capped at ~10 MB total.
- [x] Auto-update: backlog (e.g. check GitHub releases JSON, download installer) — not in M4.

### 8.7 Final pass
- [x] Re-run P4 measurements on release build; update `perf.md`. _(1 and 10 tabs; not 50.)_
- [ ] Full manual regression: every phase's acceptance list.
      _All smoke scripts pass (`notes/P8-findings.md`); the hand checks are the user's, gathered in
      `plan/manual-checklist.md`._
- [x] README.md at repo root: features, build instructions, screenshots.

## Acceptance
- [ ] Fresh Windows user account: run installer → browser launches, can be set as default via
      Settings, links from other apps open as new tabs in the running instance.
- [ ] Uninstall removes files and registry entries (profile data optional).
