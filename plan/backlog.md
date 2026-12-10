# Backlog (after M4)

Ideas to pick from once the core phases are done. Move an item into a new phase file when
starting it.

## UI / UX
- Vertical tabs (sidebar) with tree-style grouping.
- Tab groups with colors and collapse.
- Split view: two pages side by side in one window (two visible controllers, two rects).
- Workspaces / spaces (sets of tabs per context, like Arc).
- Command palette (Ctrl+K): tabs, history, bookmarks, actions — all GPUI.
- GPUI-native new-tab page (top sites, search) — needs WebView hidden for that tab.
- Tab hover previews (`CapturePreview` thumbnails, cached).
- Link-hover status bubble (from `StatusBarTextChanged`), drawn outside content area or as popup.
- Compact mode (single row: tabs + omnibox).

## Power features
- Userscripts / per-site CSS (`AddScriptToExecuteOnDocumentCreated`).
- Global dark mode for all sites (injected CSS / Chromium force-dark flag — measure).
- Picture-in-picture for videos.
- Built-in password manager (encrypted with Windows DPAPI) — large, security-sensitive.
- AI sidebar (summarize page, ask about page) using page text via `ExecuteScript`.
- Extensions: evaluate WebView2 browser-extension support (`AreBrowserExtensionsEnabled`,
  `AddBrowserExtension`) for uBlock-style MV3 extensions.
- Import from Chrome/Edge: bookmarks, history (read their SQLite), passwords (no).
- Detect unsaved form data before discarding tabs.

## Platform
- Auto-update.
- Code signing (skipped for 0.1 on 2026-12-10). Routes: SignPath Foundation (free for open-source
  projects; needs an OSI license, which the repo lacks) or Azure Artifact Signing (paid monthly).
- macOS/Linux backends (wry or per-OS) behind `PageView`.
- Composition hosting (ADR-004 option 4).

## Performance follow-ups (from P4)
- **Startup: GPUI platform init is ≈ 400 ms of a 440 ms start** (Direct3D device + DirectWrite,
  `Application::new()`), over the 300 ms budget. Options: vendor/patch GPUI's device creation, try
  another adapter, create the device on a thread while the rest of `main` runs; re-measure a cold
  start after a reboot.
- Start the WebView2 environment before `Application::new()` so the browser process launches while
  GPUI initialises (saves up to ≈ 240 ms until the first page can load).
- "Keep this tab alive" mark (exempt from suspend/discard), and a setting for the lifecycle policy.
- Discarded tabs lose scroll position and history; keep them when session restore exists (P5).
- Import bookmarks from a Chrome/Edge `Bookmarks` JSON file (needs a file picker; the storage side is
  ready: `bookmark_add_folder` / `bookmark_add_url`).

## From P5
- Search-engine suggestions (DuckDuckGo `ac/`), off by default, behind a setting (P8).
- Inline autocomplete of the host in the address bar.
- Import bookmarks from Chrome/Edge (`Bookmarks` JSON; needs a file picker).

## From P6
- Extensions (ADR-010): a toolbar popup for extensions; updating one in place (today: remove, add the
  newer file); whether they run in private windows; what allowing them costs at startup.
- Follow `!#include` in uBlock's `filters.txt` (ten more files; ask the user first); `$redirect`
  resources; a way to move to a newer uBlock release than the pinned one; refresh `quick-fixes`
  more often than weekly.
- Element hiding inside frames.
- Rename, recolor and delete profiles; a SmartScreen setting; a settings home for "Remove link
  trackers" (P8).
- One process asking another to open a window, so picking an open profile reuses its process.

## From P7
- Close the empty tab a `target=_blank` download leaves behind.
- Warn before closing a window that is still downloading (today: the downloads are cancelled).
- Forget answers WebView2 itself saved in a profile before P7 (`ICoreWebView2Profile4`).
- A settings home for "Ask where to save downloads" (P8) and a list of all site permissions.
