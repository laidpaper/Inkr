# PD — Visual Design ("Paper & Ink")

**Goal:** Give the browser its own look: an editorial, Medium-like mood with warm beige paper,
warm near-black text, a big serif for our own pages, and quiet Inter-set controls. Then put the
design foundations (tokens, fonts, icons) into code **before** P1 builds the tab strip, toolbar
and omnibox.

**Read first:** [`plan/design/design-spec.md`](../design/design-spec.md) (source of truth) and
[`plan/design/mockup.html`](../design/mockup.html) (open in a browser to see it).

**Order:** do PD.1–PD.5 right after P1.1, then continue P1 from task 1.2. All P1 UI follows the
spec's metrics and component states.

## Tasks

### PD.1 Design approved
- [x] Spec and mockup written (2026-11-27).
- [x] User approved the look (2026-11-27).

### PD.2 Fonts
- [ ] Download **Newsreader** (variable, with `opsz` axis) and **Inter** (variable) TTFs from their
      official Google Fonts GitHub repos into `assets/fonts/`, with each `OFL.txt`.
- [ ] Load at startup, before opening the window:
      `cx.text_system().add_fonts(vec![Cow::Borrowed(include_bytes!("../../../assets/fonts/…"))])`.
- [ ] Verify in the running app that weights 400 and 500 render for both families. If the variable
      fonts don't render weights correctly in GPUI, bundle static Regular + Medium instead and
      note it in `plan/notes/`.
- [ ] Record the binary size increase in `plan/notes/perf.md` (expected ≈ 1–1.5 MB).

### PD.3 Icons
- [x] Copy the Lucide SVGs listed in spec §6 into `assets/icons/`, set `stroke-width="1.6"`,
      add Lucide's ISC `LICENSE` as `assets/icons/LICENSE`.
- [x] `AssetSource` in `crates/ui` (or `app`) serving `icons/*.svg` via `include_bytes!`, plus
      the aliases gpui-component expects (`icons/close.svg`, `icons/loader.svg`,
      `icons/circle-x.svg`); register with `Application::new().with_assets(..)`.
- [x] `ui::icons::Icon` enum implementing `gpui_component::IconNamed`.

### PD.4 Tokens in code
- [x] `crates/ui/src/theme.rs`: `Palette` (spec §2) with `PAPER` and `INK`, `metrics` (§4) and
      type scale (§3) constants. Active palette stored as a GPUI global; small trait so views can
      call `cx.palette()`.
- [x] `ui::theme::apply(window, cx)`: pick Paper/Ink from `window.appearance()`, run
      `Theme::sync_system_appearance`, then overwrite gpui-component theme fields per the spec §8
      mapping table (colors, `font_family = "Inter"`, `font_size = 14`, `radius = 9`,
      `radius_lg = 12`).
- [ ] Call `apply` at startup and from `cx.observe_window_appearance`. Switching Windows between
      light and dark updates the app live.

### PD.5 Check against the mockup
- [x] Replace the P0 placeholder top bar colors with tokens (no hard-coded colors anywhere in
      `ui`/`app`; grep for `rgb(` outside `theme.rs`).
- [ ] Screenshot the app in light and dark; compare to the mockup; save the screenshots to
      `plan/design/screenshots/` (PNG) and note any intentional differences in the spec.

## Acceptance
- [ ] App chrome uses Paper colors in Windows light mode and Ink in dark mode, switching live.
- [ ] Inter renders for UI text; Newsreader renders on a test heading.
- [ ] Icons render crisply at 14/16/18 px at 100% and 150% display scale.
- [x] No color literals outside `crates/ui/src/theme.rs`.
