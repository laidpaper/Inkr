# P10 — Blitz Reader Mode (optional)

**Goal:** A "reader view" that re-renders article content with Blitz (pure Rust HTML/CSS
engine, no JS) inside GPUI — instant, tiny memory, and drawn by GPUI so it has **no airspace
problem**.

**Status:** Experimental. Blitz is alpha; re-evaluate its maturity before starting
(`blitz-dom`, `blitz-html`, `blitz-paint`/`anyrender` crates; check versions and examples).

## Approach
1. Extract the article from the live page: inject a readability script (e.g. Mozilla
   Readability.js, Apache-2.0 — check license and bundle it) via `ExecuteScript`, returning
   cleaned HTML + title + byline.
2. Wrap it in our own reader stylesheet (font, width, light/dark/sepia).
3. Render with Blitz into an image buffer (CPU renderer) or a GPU texture, sized to the content
   area; display in GPUI with scrolling; re-render on resize / scroll (or render tall and scroll
   the image for MVP).
4. While reader view is active, hide the WebView2 page for that tab.

## Tasks
- [ ] Spike: standalone example rendering a static HTML string with Blitz into a PNG. Record
      crate versions, API, render time for a 5k-word article.
- [ ] Spike: show that image in a GPUI element with scrolling.
- [ ] Readability extraction via injected script; JSON back to Rust.
- [ ] Reader toggle button in omnibox (shown when extraction succeeds) + F9 shortcut.
- [ ] Link clicks in reader view → hit-test via Blitz layout → navigate the tab (exit reader).
- [ ] Text selection/copy (may be hard with an image approach — document limitations).
- [ ] Settings: font size, width, theme.

## Acceptance
- [ ] Long news article opens in reader view in < 100 ms after extraction, readable in all themes.
- [ ] Memory for reader view negligible vs page (measured).
- [ ] Toggling back restores the original page state (scroll position).

## Alternative if Blitz isn't ready
Render the extracted article with GPUI text elements directly (headings, paragraphs, images,
links) — less faithful CSS but zero extra dependencies.
