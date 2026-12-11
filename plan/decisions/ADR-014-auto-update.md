# ADR-014: Auto-update from GitHub releases, on by default

- **Status:** Accepted (2026-12-10; the user chose "on by default")

## Context
Inkr ships unsigned builds from a hand-run Build workflow (P9 9.2). Without updates, installed
copies stay on whatever version people first downloaded. The vision promises no telemetry of our
own, so an update check must send nothing about the user.

## Decision
- **Setting "Check for updates daily"** (Settings → General), `Settings::check_for_updates`,
  **on by default**. Stated in `PRIVACY.md`.
- **Once a day** (`core::update::check_due`, time kept in `%LOCALAPPDATA%\Inkr\updates\checked`)
  the app asks `GET api.github.com/repos/laidpaper/Inkr/releases/latest`. That endpoint never
  returns a pre-release, which is why `latest-build` is published as one. Only versions
  `X.Y.Z` (tag `vX.Y.Z`) count, compared with the running build's `CARGO_PKG_VERSION`.
- **Installed copies** (the exe is in `%LOCALAPPDATA%\Programs\Inkr`) download `InkrSetup.exe` and
  `SHA256SUMS` from the release, keep the installer only if its SHA-256 matches, and show a notice
  bar "Inkr X is ready to install" with **Restart to update**. That saves every window to the
  session, starts the installer with `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /update=1`, and
  closes the windows; the installer starts Inkr again (`[Run]` entry checked by `IsUpdate`). A
  downloaded installer is offered again at the next start until it is installed.
- **Copies not installed** (a plain `inkr.exe`, a developer build) only show "Inkr X is out" with
  a link to the release page. Debug builds and scripted runs never ask, unless a test sets
  `INKR_UPDATE_URL`.
- HTTP through `ureq` with Windows' TLS, as for the filter lists (ADR-007); limits of 1 MB for the
  description and checksums and 64 MB for the installer.

## Consequences
- The checksum guards against a broken or truncated download, not against someone who can change
  the release itself (both files come from the same place). Signing would close that; skipped for
  now (P8, backlog).
- Settings are per profile, so the check follows the profile that is running; any profile's check
  serves the whole installation.
- Not checked on Windows yet: the whole flow needs two real releases (`manual-checklist.md` 34).
