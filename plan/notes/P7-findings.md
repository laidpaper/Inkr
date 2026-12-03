# P7 findings

## 7.1 Downloads
- Wiring: `decisions/ADR-011`. `EngineEvent::Download { id, event }` (one variant with a
  `DownloadEvent`, instead of several `Download*` variants); the model is `core::DownloadItem`.
- WebView2 stops reporting a download once the controller that started it is closed (the transfer
  itself goes on). A closed tab's page is therefore kept, hidden, muted and on `about:blank`, until
  its downloads are over. Closing the window cancels them.
- A navigation that turns into a download raises no `SourceChanged`: the engine reports the page's
  address, title and history again, or the tab would keep (and restore) the download's address.
- The save dialog is GPUI's `prompt_for_new_path`; "Ask where to save downloads" is a row of the
  browser menu until P8 has settings.
- A scripted run names the download folder with `INKR_DOWNLOAD_DIR`, and logs instead of opening
  files or Explorer.
- Not checked: a download that fails midway and is resumed; a `target=_blank` download leaves an
  empty tab behind.

## 7.2 Permissions
- `EngineEvent::PermissionRequested` + `inkr_engine::permissions::answer`. `SavesInProfile` is set
  to false, so `site_permissions` is the only memory. Answers WebView2 had saved in the profile
  before P7 stay in force there and are not listed.
- A private window starts with the profile's refusals only.
- The site menu reopens 150 ms after a choice: opened at once it is closed by the window being made
  active again.
- "Clear site data": cookies through the cookie manager, the rest through DevTools
  `Storage.clearDataForOrigin`; saved permissions are kept.
- This machine reports no camera (`NotFoundError`, no request raised). The scripted run adds
  `--use-fake-device-for-media-stream`; a real camera or microphone was not tried.

## 7.3 Certificate errors
- `ServerCertificateErrorDetected` is answered at once (`CANCEL`, or `ALWAYS_ALLOW` for an origin
  the user went on to). Only an error for the address of the running navigation is reported; one of
  a subresource just fails.
- A cancelled navigation does not replace the page in the engine, so "Go back" only drops the
  warning and asks the engine to say again what the page is (`PageView::report_page`).
- The allowed origins live in the process; a restart forgets them.
- `scripts/p7-smoke.ps1` serves an untrusted certificate with Git's `openssl s_server` and, when it
  answers, also visits `https://expired.badssl.com/` (checked 2026-12-03: our warning shows).
