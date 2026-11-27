# ADR-005: Custom title bar — the tab strip is the title bar, built in P1

- **Status:** Accepted (2026-11-27, at the user's request)
- **Supersedes:** the placement of task 8.2 ("Custom title bar") in P8.

## Context
The tab strip already exists (P1) and sits *below* the native Windows title bar, which wastes a
row of height, ignores the Paper/Ink theme (it stays light in the dark theme) and does not match
the design spec ("When tabs move into the title bar the tab strip *is* the title bar"). P8 had
planned this late as polish; the user asked to do it now, while the strip is fresh and
self-contained.

## Decision
1. The window is created with `TitlebarOptions { appears_transparent: true, .. }`: Windows draws no
   title bar and GPUI treats the top of the client area as ours (resize borders and the maximized
   frame are still handled by GPUI).
2. The 44px tab strip is the title bar. At its right end: **Minimize, Maximize/Restore, Close** as
   plain colored circles with no glyph (macOS/Linux style; amended 2026-11-27 at the user's
   request, replacing the 46px Windows-style caption buttons). Colors and metrics are in
   `plan/design/design-spec.md`;
   `window_controls::SIDE` switches the group between the right and left end.
3. **Hit testing (Windows):** GPUI answers `WM_NCHITTEST` with the *first* registered
   `WindowControlArea` whose hitbox is under the mouse. So:
   - the Min/Max/Close buttons carry `WindowControlArea::{Min,Max,Close}` and are *siblings* of the
     drag area, never children of it (a parent registered earlier would win);
   - one filler/background region carries `WindowControlArea::Drag`; tabs and the "+" button call
     `.occlude()` so clicks on them reach their own handlers instead of becoming a window drag;
   - double-click on a drag region maximizes through Windows' default caption behavior; the Max
     button gets Windows 11 snap-layouts for free (`HTMAXBUTTON`).
4. The circles carry no icons, so the window-control icons added for the Windows-style version were removed.
5. The window title (taskbar, Alt+Tab) is still set with `window.set_window_title`.

## Corrections found by testing with real mouse input (2026-11-27)
The first version of this design answered `WM_NCHITTEST` correctly but did nothing with a real
mouse: drag, double-click and the three buttons were dead. Two things were missing:
- **`occlude()` on the drag region and on each window button.** GPUI's focus handling calls
  `prevent_default()` on every mouse-down over a focusable element, and the app's root view must be
  focusable (keyboard shortcuts). For non-client clicks GPUI treats "default prevented" as "handled"
  and never passes the click to Windows. Blocking the mouse keeps the root out of the click.
- **A 4px blocking band at the very top of the strip** (`RESIZE_BAND`). GPUI only offers the top
  resize border when no window-control area matches, so without the band the window could not be
  resized from its top edge.
`WM_NCHITTEST` probing alone is not enough to verify this; use real input (see
`plan/notes/P1-findings.md`).

## Consequences
- P8 task 8.2 shrinks to the nice-to-have leftovers; P1 gains task 1.8.
- The content area starts 44 + 52 px from the top of the client area, as before; no engine change.
- Dragging, snapping, double-click-maximize and the Min/Max/Close behavior depend on GPUI's hit
  testing, so they need a manual check (they cannot be driven by posted window messages).
- Fullscreen (F11) hides nothing special: GPUI skips caption hit-testing in fullscreen.
