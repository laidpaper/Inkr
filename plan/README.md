# Inkr — Implementation Plan

_(Called V-Browser until 2026-12-02; see `decisions/ADR-006-product-name.md`.)_

A fast, lightweight desktop browser for Windows.
**UI:** GPUI (Zed's GPU UI framework) · **Engine:** Microsoft WebView2 (via `webview2-com`) · **Language:** Rust

> This folder is the single source of truth for *what* to build and *in what order*.
> Implementers (human or AI) work **one phase at a time**, tick checkboxes as they go,
> and record anything surprising in `notes/` or a new ADR in `decisions/`.

## How to use this plan

1. Read `00-vision.md` (what & why) and `01-architecture.md` (how) once.
2. Check the **Status** table below to find the current phase.
3. Open that phase file in `phases/`, work through tasks **top to bottom**.
4. After each task: build, run, tick the checkbox `[x]`, commit.
5. When every acceptance criterion of a phase passes, mark the phase ✅ here.
6. If reality disagrees with the plan (API missing, crate changed), **don't silently
   improvise**: write what you found in `notes/` and update the plan/ADR.

## Documents

| File | Purpose |
|---|---|
| [00-vision.md](00-vision.md) | Goals, non-goals, performance budgets |
| [01-architecture.md](01-architecture.md) | Crate layout, threading, data flow, key mechanisms |
| [02-tech-stack.md](02-tech-stack.md) | Dependencies, versions, build profiles |
| [03-conventions.md](03-conventions.md) | Code style, errors, logging, unsafe/COM rules, testing, git |
| [backlog.md](backlog.md) | Feature ideas *after* the core phases |
| [manual-checklist.md](manual-checklist.md) | Every check that needs a person on Windows, with results |
| [decisions/](decisions/) | Architecture Decision Records (ADRs); the product name is ADR-006, updates ADR-014 |
| [notes/](notes/) | Findings from spikes and implementation (created as needed) |
| [design/](design/) | Visual design: `design-spec.md` (source of truth) and `mockup.html` |
| [reviews/](reviews/) | Code reviews per phase — **open findings must be fixed before the next phase** |

## Status

| Phase | File | Status |
|---|---|---|
| P0 — Bootstrap & spike | [phases/P0-bootstrap-spike.md](phases/P0-bootstrap-spike.md) | ✅ Done |
| PD — Visual design ("Paper & Ink") | [phases/PD-visual-design.md](phases/PD-visual-design.md) | ✅ Done (closed 2026-11-27 at the user's request). Unverified: live light/dark switch, 125/150% scale, mockup side-by-side — see `notes/P1-findings.md` |
| P1 — Browser shell UI | [phases/P1-shell-ui.md](phases/P1-shell-ui.md) | ✅ Done (closed 2026-11-27 at the user's request). Unverified: live light/dark switch, 125/150% scale, snap-layout popup, hand-test of window drag/resize. Tab drag-reorder moved to P3 |
| P2 — Multi-tab engine | [phases/P2-multi-tab-engine.md](phases/P2-multi-tab-engine.md) | ✅ Done (closed 2026-12-01 at the user's request; smoke-tested with `scripts/tabs-smoke.ps1`). Unverified: Ctrl+Shift+T and a real link click by hand — see `phases/P2-multi-tab-engine.md` |
| P3 — Navigation & interaction | [phases/P3-navigation.md](phases/P3-navigation.md) | ✅ Done (closed 2026-12-02 at the user's request). Built and smoke-tested (`scripts/p3-smoke.ps1`, `scripts/windows-smoke.ps1`). Unverified by hand: real key combinations in a focused page, Ctrl+wheel zoom, find on a long page, real fullscreen (F11, YouTube), DevTools, menu placement when maximized. Middle-click Back/Forward skipped (optional) |
| P4 — Performance & memory | [phases/P4-performance.md](phases/P4-performance.md) | ✅ Done (closed 2026-12-02 at the user's request). Built and measured (`notes/perf.md`): 50 tabs 3,335 → 360 MB engine memory, 200-tab strip 1.1 ms/frame. Not met: start to first frame 440 ms vs 300 ms (GPUI platform init, follow-up in `backlog.md`); 50 restored tabs wait for P5; audio tab for 20 min by hand |
| P5 — History, bookmarks, sessions | [phases/P5-data.md](phases/P5-data.md) | ✅ Done (2026-12-02). History, bookmarks, session restore, suggestions and per-site zoom work and are checked by `scripts/p5-smoke.ps1` on a hidden desktop. Not done: import from Chrome/Edge, search-engine suggestions, inline autocomplete of the host (all in `backlog.md`) |
| P6 — Privacy, ad-block, profiles | [phases/P6-privacy.md](phases/P6-privacy.md) | ✅ Done (2026-12-03). Blocking, per-site shield, profiles, private windows, clearing data; checked by `scripts/p6-smoke.ps1` and, with the real lists, `scripts/filters-real.ps1`. Generic hiding, uBlock Origin's scriptlets (`decisions/ADR-009`, `scripts/scriptlets-real.ps1`), a global switch and browser extensions (`decisions/ADR-010`) added the same day |
| P7 — Downloads, permissions, dialogs | [phases/P7-downloads-permissions.md](phases/P7-downloads-permissions.md) | ✅ Done (2026-12-03). Our own download bar and page, permission bar and site menu, certificate warning, sign-in form and popup blocker (`decisions/ADR-011`), checked by `scripts/p7-smoke.ps1` on a hidden desktop. Camera checked with Chromium's fake device only. Not checked: a real camera or microphone, the Windows notification toast, resuming a failed download |
| P8 — Settings, polish, packaging | [phases/P8-polish-packaging.md](phases/P8-polish-packaging.md) | 🟨 Built and smoke-tested (`scripts/p8-smoke.ps1`); the installer compiles in the hand-run Build workflow. Open: install, default-browser registration, uninstall, snap layouts and the manual regression, all by hand on Windows (`manual-checklist.md` 1–8). WebView2 bootstrapper moved to P9; code signing skipped for now |
| P9 — Release 0.1: verify, update, ship | [phases/P9-release.md](phases/P9-release.md) | 🟨 Started 2026-12-10. Manual checklist written (`manual-checklist.md`) |
| P10 — Blitz reader mode (optional) | [phases/P10-blitz-reader.md](phases/P10-blitz-reader.md) | ⬜ Not started (numbered P9 until 2026-12-10) |

Legend: ⬜ not started · 🟨 in progress · ✅ done · ⏸ blocked (see notes)

## Milestones

- **M1 "It browses"** = P0–P3: tabs, address bar, navigation, shortcuts. Usable daily-ish.
- **M2 "It's fast"** = P4: measured to hit the budgets in `00-vision.md`.
- **M3 "It remembers"** = P5: history, bookmarks, session restore.
- **M4 "Daily driver"** = P6–P8: ad-block, downloads, settings, installer.
- **M5 "Release 0.1"** = P9: checked by hand, versioned releases, auto-update.
