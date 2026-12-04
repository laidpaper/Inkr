# ADR-004: Handling UI that overlaps the web page ("airspace")

- **Status:** Accepted (2026-11-27) — P0 spike confirmed popup windows (strategy 2) work

## Context
Each tab's page is a WebView2 child HWND. GPUI cannot draw on top of it inside its rectangle.
Omnibox suggestions, menus, context menus and popovers naturally overlap the page.

## Decision (layered)
1. **Avoid overlap by layout:** find bar, permission bar, download bar, bookmarks bar live
   *outside* the content area — the content area shrinks instead.
2. **Overlapping popups = separate GPUI windows** (`WindowKind::PopUp`, borderless), positioned
   in screen coordinates relative to the anchor; closed on blur/Escape/click outside.
3. **Fallback** (if 2 misbehaves on Windows): snapshot page with `CapturePreview` → hide WebView
   → draw snapshot in GPUI → draw popup normally → restore on close.
4. **Future:** WebView2 visual hosting (`ICoreWebView2CompositionController` + DirectComposition)
   to composite GPUI above the page. Only if 2 and 3 prove insufficient.

## P0 spike result
A borderless `WindowKind::PopUp` window opened from the top bar appears as its own window over the
WebView2 area, closes on Escape and on click outside (deactivation), as the user verified by
running the app. Caveats found (see `plan/notes/P0-findings.md`): position popups from the real
HWND screen rect — not `window.bounds()`, which returns the restored rect when maximized — and pass
the main window's `display_id`, because GPUI falls back to a large default size when it can't
validate the requested bounds against a display. Strategy 3 (snapshot fallback) is not needed yet.

## Prerequisite found in P0: GPUI must not use DirectComposition
GPUI's default DirectComposition rendering hides every child HWND, so the page is invisible. The
app sets `GPUI_DISABLE_DIRECT_COMPOSITION=1` at startup (see `plan/notes/P0-findings.md`). Strategy 4
(DirectComposition visual hosting) would need a different approach to GPUI's renderer.

## Consequences
- Popup windows need focus handling (closing on deactivate) and correct DPI positioning.
- One helper, `ui::popup::open_popup(anchor_bounds, content)`, is used for all overlapping popups
  so the strategy can change in one place.
- A popup that must not take the keyboard (the address bar suggestions) is shown, moved and sized
  only with `engine::show_without_activating` / `engine::place_without_activating`: GPUI's
  `Window::resize` activates the window on Windows (issue #1, `notes/issue-1-suggestions-focus.md`).
  Such a popup does not move with its owner by itself; the owner places it again when it moves.
