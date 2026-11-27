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
2. The 44px tab strip is the title bar. Right-aligned, full strip height: **Minimize, Maximize/
   Restore, Close**, 46px wide each, hover `hover`/`press`, Close hovers `danger`.
3. **Hit testing (Windows):** GPUI answers `WM_NCHITTEST` with the *first* registered
   `WindowControlArea` whose hitbox is under the mouse. So:
   - the Min/Max/Close buttons carry `WindowControlArea::{Min,Max,Close}` and are *siblings* of the
     drag area, never children of it (a parent registered earlier would win);
   - one filler/background region carries `WindowControlArea::Drag`; tabs and the "+" button call
     `.occlude()` so clicks on them reach their own handlers instead of becoming a window drag;
   - double-click on a drag region maximizes through Windows' default caption behavior; the Max
     button gets Windows 11 snap-layouts for free (`HTMAXBUTTON`).
4. Icons are the Lucide set already used (`minus`, `square`, `copy` for restore, `x`), 14px.
5. The window title (taskbar, Alt+Tab) is still set with `window.set_window_title`.

## Consequences
- P8 task 8.2 shrinks to the nice-to-have leftovers; P1 gains task 1.8.
- The content area starts 44 + 52 px from the top of the client area, as before; no engine change.
- Dragging, snapping, double-click-maximize and the Min/Max/Close behavior depend on GPUI's hit
  testing, so they need a manual check (they cannot be driven by posted window messages).
- Fullscreen (F11) hides nothing special: GPUI skips caption hit-testing in fullscreen.
