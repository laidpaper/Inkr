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
- Code signing.
- macOS/Linux backends (wry or per-OS) behind `PageView`.
- Composition hosting (ADR-004 option 4).
