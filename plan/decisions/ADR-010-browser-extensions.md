# ADR-010: Browser extensions as the plugin route

- **Status:** Accepted and built (2026-12-03), at the user's request after a trial

## Context
The user asked whether uBlock could be a plugin instead of built in. WebView2 can load unpacked
Chromium extensions, so no plugin system of our own is needed.

## Trial (2026-12-03, temporary code, not committed)
uBlock Origin Lite `2026.1127.1828` (`uBOLite_…edge.zip`, 9.2 MB, from `uBlockOrigin/uBOL-home`,
checksum matched), with Inkr's own filtering off. Environment option
`AreBrowserExtensionsEnabled`, then `ICoreWebView2Profile7::AddBrowserExtension`.

| | Result |
|---|---|
| Adding | works, 0.7–0.9 s |
| Blocking (`fetch` to Criteo and Scorecard Research) | refused; both load without it. A `doubleclick.net` favicon still loaded |
| `gtag.js`, `gpt.js` as scripts | report "loaded" (probably uBlock's stand-ins; not checked) |
| Daily Mail front page | the banner under the menu was absent, judged from one capture |
| Restart with extensions allowed, nothing added | still installed and blocking |
| Restart with extensions not allowed | inactive |
| `dashboard.html` in a tab | works |
| `popup.html` in a tab | says "not a website": its per-site slider needs a real toolbar popup |
| Engine working set, one run each | +41 MB and +91 MB in two runs (303→344, 314→405) |

The profile also lists two extensions of Edge's own (PDF viewer, clipboard) once extensions are on.

Not tried: page-load overhead, YouTube or any video ad, full uBlock Origin (MV2), private windows,
updating or removing an extension, an extension together with Inkr's own blocking.

## Decision
- Keep the built-in blocker as the default.
- An "Extensions" page (`inkr://extensions`): add from an unpacked folder or a `.zip` the user
  chose, enable, disable, remove, open its settings page in a tab.
- While an ad-blocking extension is enabled, switch Inkr's own blocking off.
- No silent downloads or updates of extensions.

## As built
- Extensions are allowed in every environment, so all processes of a profile ask for the same.
- `inkr://extensions` ("Extensions" in the browser menu). The chosen folder or `.zip` is copied to
  `<profile>/extensions/ext-<time>` (links skipped, names that leave the folder refused, 20,000
  files / 400 MB at most), then handed to `AddBrowserExtension` through a page that is never shown.
  One top folder inside an archive is accepted.
- What the manifest says (version, settings page, whether it blocks) is kept in `kv` ("extensions").
  "Blocks" means `declarative_net_request` or the `webRequestBlocking` permission; while such an
  extension is on, Inkr's own blocking, hiding and scriptlets are off, and the shield says so.
  A private process keeps blocking itself.
- The engine's own two extensions (PDF viewer, clipboard) are not listed.
- Checked by `scripts/extensions-smoke.ps1`, with a small extension of ours and, when
  `INKR_UBOL_ZIP` names it, uBlock Origin Lite.

## Open questions
- How to offer per-site control without a toolbar popup (a popup window pointed at `popup.html`
  does not know which tab it is for).
- Environment options must match between processes sharing a user data folder: the switch has to be
  the same for every process of a profile.
