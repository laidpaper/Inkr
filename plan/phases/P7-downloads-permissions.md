# P7 — Downloads, Permissions, Dialogs

**Goal:** Replace WebView2's default UIs for downloads and permission prompts with our own,
consistent GPUI UI.

## Tasks

### 7.1 Downloads
- [x] Handle `DownloadStarting` (ICoreWebView2_4). Decide path: default Downloads folder
      (`dirs::download_dir()`), dedupe names (`file (1).pdf`); setting "ask where to save".
- [x] `put_Handled(true)` to hide the default download flyout; keep the
      `ICoreWebView2DownloadOperation` and subscribe to `BytesReceivedChanged`,
      `StateChanged`, `EstimatedEndTimeChanged`.
- [x] Emit `EngineEvent::Download*` events; `core::downloads::DownloadItem` model.
- [x] Downloads bar/panel **outside** the content area (bottom bar that shrinks content, or a
      popup window from a toolbar button). Progress, pause/resume/cancel, open, show in folder.
- [x] Downloads page (Ctrl+J) listing history (persist in SQLite `downloads` table — add migration).
- [x] Tab with active download is never discarded (P4 policy hook).

### 7.2 Permissions
- [x] Handle `PermissionRequested`: kinds (camera, mic, geolocation, notifications, clipboard
      read, multiple downloads, etc.). Take a deferral; show a GPUI **permission bar above the
      content area**: "example.com wants to use your camera — Allow / Block", remember choice.
- [x] Persist per-origin decisions (`site_permissions` table). Apply saved decisions
      immediately without UI.
- [x] Site info popup (click lock icon in omnibox): connection secure?, permissions toggles,
      clear site data.

### 7.3 Security indicators
- [x] Lock icon from scheme + `ServerCertificateErrorDetected` (ICoreWebView2_14). On cert error,
      show our interstitial-like GPUI page with "Go back" (default) and "Proceed (unsafe)".

### 7.4 Auth & dialogs
- [x] `BasicAuthenticationRequested` → GPUI popup asking username/password (we only *pass
      through* what the user types into the site's auth prompt; never store unless a password
      manager feature is added later).
- [x] JS `alert/confirm/prompt`: keep WebView2 defaults (they're modal to the page and fine).
- [x] File pickers: WebView2 default (native dialog) — verify it parents correctly.

### 7.5 Notifications
- [x] Web notifications: keep WebView2 default (Windows toast) if permission allowed; verify.

### 7.x Popup policy (found in P2)
- [x] Decide what to do with *non-user-initiated* new-window requests (scripted `window.open` /
      `a.click()` without a click). P2 opens a tab for every request, scripted or not;
      `NewWindowRequested { user_initiated }` already carries the flag. A Chrome-style popup blocker
      would drop the scripted ones and show a "popup blocked" bar (outside the content area).

## Acceptance
- [x] Download a large file: progress in our UI, pause/resume works, "Show in folder" works,
      default flyout never appears.
- [x] Camera permission prompt appears in our bar; choice persists across restarts.
- [x] Expired-cert test site (badssl.com) shows our warning page.

Checked by `scripts/p7-smoke.ps1` on a hidden desktop (2026-12-03). The camera was Chromium's fake
device (this machine has none). The flyout's absence rests on `put_Handled(true)` and on captures of
our own window. What was not checked by hand is in `notes/P7-findings.md`.
