# P1 — Browser Shell UI

**Goal:** The real browser chrome in GPUI — tab strip, toolbar, omnibox, theme, actions and
keymap — driving a **single** WebView2 page. (Multi-tab engine wiring is P2.)

**Read first:** `01-architecture.md` → "Workspace layout", "Core types", "Airspace";
`03-conventions.md` → "GPUI style".

## Tasks

### 1.1 Crates & core model
- [x] Add `crates/ui` (lib, depends on gpui, gpui-component, core).
- [x] In `core`: `TabId`, `Tab`, `TabLifecycle`, `BrowserState` per architecture doc.
- [x] `BrowserState` ops: `open_tab(url, after: Option<TabId>) -> TabId`, `close_tab(id) -> Option<TabId /*new active*/>`,
      `activate(id)`, `activate_next()`, `activate_prev()`, `activate_index(n)`,
      `move_tab(id, to_index)`, `reopen_closed() -> Option<TabId>`.
- [x] Close-tab activation rule: activate the tab to the right; if none, to the left;
      if last tab closed → open a new tab page (don't close the window in M1).
- [x] Unit tests for all ops (table-driven).

### 1.2 Theme
> **Superseded by phase PD** (`plan/phases/PD-visual-design.md`). Do PD.2–PD.5 here. All
> sizes, colors, fonts and component states in 1.3–1.5 come from `plan/design/design-spec.md`
> (e.g. tab strip 44 / tabs 36, toolbar 52, omnibox pill 38) — not the older numbers below.
- [x] Theme tokens, fonts, icons and light/dark switching done per PD. _(Live switch of the Windows setting still to be tried by hand.)_

### 1.3 Tab strip (`ui::tab_strip`)
- [x] Horizontal list of tabs: favicon (placeholder dot until P2), title (ellipsis), close
      button (visible on hover/active), loading spinner when `loading`.
- [x] Tabs shrink as count grows (min width ~ 48px then horizontal scroll).
- [x] "+" new-tab button after last tab.
- [x] Click = activate, middle-click = close, close button = close.
- [ ] Drag to reorder (GPUI `on_drag` / `on_drop`) — **not done in P1; moved to P3 task 3.7.**
- [x] Callbacks only (`on_activate`, `on_close`, `on_new`, `on_move`); no engine knowledge.

### 1.4 Toolbar (`ui::toolbar`)
- [x] Back, Forward, Reload/Stop (toggles with loading), Omnibox, Menu (⋯) button. _(The ⋯ button is inert until its popup menu lands in P3.)_
- [x] Back/Forward disabled state from `can_go_back/forward`.
- [x] Icons: gpui-component icons or small SVGs in `assets/icons/`.

### 1.5 Omnibox (`ui::omnibox`)
- [x] gpui-component `Input` (single line). Shows current URL when not focused; selects all
      on focus; Enter submits; Escape restores URL and blurs.
- [x] `core::url_input::resolve(text, search_template) -> String`:
      - has scheme (`http`, `https`, `file`, `about`, `edge`?) → as is
      - looks like host (`foo.com`, `localhost:3000`, IPv4/IPv6, contains `.` and no spaces)
        → prefix `https://` (`http://` for localhost/IPs)
      - otherwise → search URL (default `https://duckduckgo.com/?q={}`; percent-encode)
- [x] Table-driven tests for `resolve` (≥ 15 cases incl. `localhost:8080`, `192.168.1.1`,
      `what is rust`, `rust-lang.org/learn`, `file:///C:/x.html`).
- [x] No suggestion dropdown yet (P5).

### 1.6 Actions & keymap
- [x] `core::shortcuts::ShortcutKey` enum + table: NewTab Ctrl+T, CloseTab Ctrl+W, ReopenTab
      Ctrl+Shift+T, FocusOmnibox Ctrl+L / Alt+D / F6, NextTab Ctrl+Tab / Ctrl+PgDn,
      PrevTab Ctrl+Shift+Tab / Ctrl+PgUp, SelectTab1..8 Ctrl+1..8, LastTab Ctrl+9,
      Reload F5 / Ctrl+R, HardReload Ctrl+F5 / Ctrl+Shift+R, Back Alt+Left, Forward Alt+Right,
      ZoomIn Ctrl+= / Ctrl++, ZoomOut Ctrl+-, ZoomReset Ctrl+0, Find Ctrl+F, DevTools F12,
      Fullscreen F11, NewWindow Ctrl+N (P3+).
- [x] `app/src/actions.rs` with `gpui::actions!(vbrowser, [...])` matching the table.
- [x] `app/src/keymap.rs` builds `KeyBinding`s from the table (`cx.bind_keys`).
- [x] `BrowserWindow` handles actions with `.on_action(cx.listener(...))`.

### 1.7 Layout & single page wiring
- [x] `BrowserWindow` layout: column [ TabStrip | Toolbar | ContentArea(flex_1) ].
- [x] Engine still drives one page; tab strip shows `BrowserState` tabs but all tabs
      navigate the same page for now (temporary — P2 fixes). Or simply allow one tab.
- [x] Omnibox submit → navigate; title/url/loading/history events update the active Tab.
- [x] Register `SourceChanged`, `NavigationStarting`, `NavigationCompleted`, `HistoryChanged`,
      `DocumentTitleChanged` in the engine and map to `EngineEvent`s.

### 1.8 Custom title bar (ADR-005 — moved here from P8 task 8.2)
- [x] Window created with `TitlebarOptions { appears_transparent: true, .. }`; the tab strip is the
      title bar (no native caption).
- [x] `ui::window_controls`: Minimize, Maximize/Restore, Close as colored circles (macOS/Linux
      style, plain circles, see design spec) at the strip's right end; darken on hover; grey when
      the window is inactive. _(Restyled from Windows-style buttons on 2026-11-27; verified with
      `scripts/ui-smoke.ps1`: hit codes, hover darkening, grey when inactive, Minimize/Maximize/
      Restore/Close and double-click maximize. Clicks were not tried with a real mouse.)_
- [x] Hit testing per ADR-005: controls are siblings of the drag region and carry
      `WindowControlArea::{Min,Max,Close}`; empty strip is `Drag`; tabs and "+" `.occlude()`.
- [x] Verified: empty strip → drag/double-click-maximize, tabs and "+" still click, Min/Max/Close
      work, resize borders work, maximized and dark theme look right.
      _(Verified with real mouse input on the running app: drag, double-click maximize,
      Minimize/Maximize/Close clicks, resizing from all four edges and a corner, tabs and "+" still
      clicking; plus light/dark/maximized visuals. **Not verified:** the Windows 11 snap-layout
      popup on the Maximize button.)_

## Acceptance
- [x] Type `rust-lang.org` + Enter → loads https://www.rust-lang.org/, title shows in tab,
      URL in omnibox, reload button toggles to stop while loading.
- [x] Type `gpui framework` → DuckDuckGo search results.
- [x] Back/Forward buttons enable/disable correctly and work.
- [x] Ctrl+L focuses omnibox **when GPUI has focus** _(user confirmed with a real keyboard, 2026-11-27)_ (page-focused shortcuts are P3).
- [ ] Light/dark follows Windows setting. _(Both themes verified via `VBROWSER_THEME`; live switch of the Windows setting not yet tried.)_
- [x] `cargo test -p core` passes.

## Pitfalls
- Clicking the omnibox must move keyboard focus from the WebView2 HWND to GPUI. If it doesn't,
  call `SetFocus(gpui_hwnd)` via an engine helper (`EngineHost::release_focus()`).
- Don't put any GPUI overlay on top of the content area (airspace).
