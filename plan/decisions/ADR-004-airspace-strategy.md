# ADR-004: Handling UI that overlaps the web page ("airspace")

- **Status:** Proposed — confirm primary strategy with the P0 spike (task 0.9)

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

## Consequences
- Popup windows need focus handling (closing on deactivate) and correct DPI positioning.
- One helper, `ui::popup::open_popup(anchor_bounds, content)`, is used for all overlapping popups
  so the strategy can change in one place.
