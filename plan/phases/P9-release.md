# P9 — Release 0.1: verify, update, ship

_Added 2026-12-10. The Blitz reader, numbered P9 until then, is now P10._

**Goal:** Turn the M4 build into something a person can install from a release page and keep up to
date: one gathered hand check, versioned releases, auto-update, a WebView2 runtime fallback in
the installer, crash reports for non-Rust crashes and the startup
budget met.

**Ground rules kept from today:** the Build workflow stays `workflow_dispatch` only (no push or tag
triggers); all `unsafe`/`windows` code stays in `crates/engine/src/webview2/`; no telemetry.

## Tasks

### 9.1 One manual checklist
- [x] `plan/manual-checklist.md`: every "Unverified" / "Not checked" item from the README status
      table and the findings files (P1 light/dark switch and 125/150% scale, P2 Ctrl+Shift+T, P3
      keys in a focused page and F11, P4 audio tab 20 min, P7 real camera and toast, P8 install,
      default browser, snap layouts, ADR-013), each with steps and a result column.
- [ ] Walk it once on the installed build; file a bug issue for each failure; record results in
      `notes/P9-findings.md`.

### 9.2 Versioned releases (hand-run)
- [x] Build workflow: a `release` input. When ticked (master only), it creates release
      `v<version>` (version from `Cargo.toml`) with `InkrSetup.exe`, `inkr.exe` and `SHA256SUMS`,
      and stops if the release exists. `latest-build` works as before and gets `SHA256SUMS` too.
- [x] `CHANGELOG.md`; the release body is the changelog section.
- [ ] Cut the first release (`0.1.0`, already the version) once the manual checklist passes:
      `gh workflow run build.yml -f release=true`. _By hand, the user's call._

### 9.3 Auto-update
- [x] ADR-014 (`decisions/ADR-014-auto-update.md`): once a day, GitHub's `releases/latest`; the
      setting "Check for updates daily" is on by default (the user's choice, 2026-12-10) and
      stated in `PRIVACY.md`.
- [x] `core::update`: parse the release JSON, compare versions, find the installer and its
      checksum, when a check is due; unit tests.
- [x] `app::update`: download in the background, check SHA-256 against `SHA256SUMS`, notice bar
      "Inkr X is ready to install" / "Restart to update", which saves every window and runs the
      installer silently; the installer starts Inkr again. A copy that was not installed only
      links to the release page.
- [x] Settings → General: the switch, "Check now" and the version.
      _Compiled and linted for Windows from Linux; not run: `manual-checklist.md` 34._

### 9.4 Installer: WebView2 runtime and upgrades
- [x] Chain the Evergreen bootstrapper: if the runtime's `pv` value is missing (per machine or per
      user), the installer downloads `MicrosoftEdgeWebview2Setup.exe` from Microsoft and runs it
      with `/silent /install` without elevation (a per-user runtime). Downloaded at install time,
      not bundled, so nothing of Microsoft's is redistributed. A failed download does not stop the
      install. _Written, not yet compiled or run: needs the hand-run Build and
      `manual-checklist.md` 1b._
- [ ] Installing over an older version keeps profiles and settings; a running Inkr is closed and
      restarted. _The installer never touches `%LOCALAPPDATA%\Inkr`; to be checked by hand
      (`manual-checklist.md` 5)._
- [ ] Add `.pdf` to the file associations only if PDFs open well in our tab (decide in testing).

### 9.5 Code signing: skipped for 0.1
- [x] Decided 2026-12-10 (Vinh): no signing for now, to keep things simple. Releases ship the
      unsigned `inkr.exe` and installer; Windows SmartScreen will warn on first run ("More info",
      "Run anyway"), and the README says so. Signing stays in `backlog.md` (SignPath Foundation
      needs an OSI license; Azure Artifact Signing is paid).

### 9.6 Crash reports for non-Rust crashes
- [x] An unhandled-exception filter writes a minidump next to the panic reports
      (`crashes\crash-<ms>-<pid>.dmp`, same naming so they sort together), newest 10 kept; the
      next start logs the newest dump. `crates/engine/src/webview2/crash_dump.rs`; it allocates
      nothing while crashing. Debug builds crash on purpose with `INKR_CRASH=access-violation`.
      _Type-checked and linted for Windows from Linux; not run: `manual-checklist.md` 31._
- [ ] Settings → General: "Open crash folder". Nothing is ever uploaded.
      _Left for a change that can be built on Windows (UI crates do not build from the cloud
      session)._

### 9.7 Startup under 300 ms
- [ ] Start the WebView2 environment before `Application::new()` (backlog: saves up to ≈ 240 ms
      until the first page can load).
- [ ] Try creating GPUI's Direct3D device off the main thread or with a different adapter; if it
      needs a GPUI patch, record it in `notes/` and keep it small.
- [ ] Re-measure with `scripts/perf-run.ps1` on the release build, cold after a reboot; update
      `perf.md`.

### 9.8 Daily-driver papercuts (pick by time left)
- [x] Warn before closing a window that is still downloading (was: cancelled silently). GPUI's
      system prompt, "Close and cancel" / "Keep downloading"; scripted runs are not asked.
- [x] Close the empty tab a `target=_blank` download leaves behind (`Tab::shows_only_download`;
      only tabs a page opened). _Both checked by compiling and linting for Windows; not run:
      `manual-checklist.md` 32–33._
- [ ] ADR-013 follow-up: on the UHD 630 machine, test whether a narrower switch than
      `--disable-gpu` prevents the freeze; update `core::NO_ACCELERATION_ARGUMENTS` if so.

## Acceptance
- [ ] Every row of `plan/manual-checklist.md` passes or has an open issue.
- [ ] `v0.1.0` is on the releases page, built by a hand-run workflow, with checksums.
- [ ] Fresh Windows user account without the WebView2 runtime: installer gets the runtime, Inkr
      starts, can be made the default browser, and links from other apps open in the running
      instance.
- [ ] A build at 0.1.0 offers 0.1.1 within a day of it being released, installs it on restart and
      keeps tabs, history and settings.
- [ ] A forced access violation (debug-only trigger) leaves a minidump in `crashes\`.
- [ ] Cold start to first frame < 300 ms on the release build, or the gap and its cause recorded
      in `perf.md` with a backlog item.
- [ ] README tells users how to get past the SmartScreen warning for the unsigned build.

## Open
- Not to be changed by this phase: the Build workflow runs only when started by hand.
