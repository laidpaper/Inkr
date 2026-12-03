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
