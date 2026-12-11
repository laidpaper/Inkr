# Inkr Design Spec — "Paper & Ink"

Visual reference: [`mockup.html`](mockup.html) (open in a browser). When the mockup and this file
disagree, **this file wins** — update the mockup.

## 1. Direction
An editorial, reading-first browser. The mood of a quality magazine or Medium-style publishing
site, translated into browser chrome:

- **Warm paper, not white.** Light theme backgrounds are cream/beige; text is warm near-black.
- **Ink, not black.** Dark theme is a warm charcoal with **beige text**, never pure white.
- **Big, confident type.** A large serif for headlines on our own pages (new tab, history,
  settings, error pages); a clean sans for controls and URLs.
- **Quiet chrome.** Few borders, no gradients, soft shadows only on floating popups. One accent
  color (deep ink green), used sparingly: focus, links, progress, selection.
- **Airy.** Slightly taller bars and more padding than Chrome/Edge. (A "Compact" density is a
  later setting, §9.)

Themes: **Paper** (light) and **Ink** (dark). Follow Windows light/dark by default.

## 2. Color tokens

| Token | Paper (light) | Ink (dark) | Used for |
|---|---|---|---|
| `chrome` | `#EFEAE0` | `#161513` | Tab strip background, title bar |
| `raised` | `#F7F4ED` | `#1E1D1A` | Toolbar, active tab, our internal pages' background |
| `field` | `#FFFDF9` | `#282622` | Omnibox and inputs (rest) |
| `field_focus` | `#FFFFFF` | `#2E2C27` | Omnibox and inputs (focused) |
| `popover` | `#FFFDF9` | `#262420` | Menus, suggestion dropdown, popups |
| `border` | `#E2DCCF` | `#34312B` | Hairlines: toolbar bottom, inputs, cards |
| `border_strong` | `#CFC7B6` | `#48443C` | Tab separators, scrollbar thumb |
| `text` | `#1F1D1A` | `#EDE6D6` | Primary text and icons |
| `text_2` | `#5F584C` | `#B8AF9D` | Secondary text, inactive tab titles, idle icons |
| `text_3` | `#948B7B` | `#857D6E` | Placeholders, URL path after host, captions, disabled |
| `hover` | `#1F1D1A` @ 6% | `#EDE6D6` @ 7% | Hover background (ghost buttons, inactive tabs, menu rows) |
| `press` | `#1F1D1A` @ 10% | `#EDE6D6` @ 12% | Pressed background |
| `accent` | `#1F6B4A` | `#7CC59C` | Focus ring, links, progress, selected row marker |
| `accent_soft` | `#1F6B4A` @ 14% | `#7CC59C` @ 16% | Focus halo, selected row background, text selection |
| `on_accent` | `#FFFDF9` | `#14130F` | Text on solid accent (primary buttons) |
| `danger` | `#B4432F` | `#E58A73` | Crash/error states, destructive actions |
| `shadow` | `rgba(60,48,28,.12)` | `rgba(0,0,0,.45)` | Popup shadow color |

Contrast (approx.): `text` on `raised` ≥ 14:1 both themes; `text_2` on `raised` ≈ 6.5:1 (Paper),
≈ 8:1 (Ink). `text_3` is for non-essential text only (≈ 3.2:1).

## 3. Typography

Fonts (both SIL Open Font License, bundled — §8):
- **Serif — Newsreader** (variable, optical sizes): headlines and editorial text on our own pages.
- **Sans — Inter** (variable): all browser controls, tab titles, URLs, menus.
- Fallbacks if loading fails: serif → `Georgia`; sans → `Segoe UI Variable`, `Segoe UI`.

| Token | Font | Size / line-height | Weight | Tracking | Used for |
|---|---|---|---|---|---|
| `display_xl` | Newsreader | 64 / 68 | 500 | -0.02em | New-tab headline |
| `display_l` | Newsreader | 44 / 50 | 500 | -0.015em | Internal page titles (History, Settings…) |
| `title` | Newsreader | 28 / 34 | 500 | -0.01em | Section titles, dialog titles |
| `lede` | Newsreader | 20 / 30 | 400 | 0 | Intro paragraph on internal pages, empty states |
| `body_serif` | Newsreader | 18 / 28 | 400 | 0 | Descriptions on internal pages, crash/error text |
| `ui_l` | Inter | 15 / 20 | 400 | 0 | Omnibox text, new-tab search field (17/24 there) |
| `ui_m` | Inter | 14 / 20 | 400 (500 active) | 0 | Tab titles, menus, buttons, bars |
| `ui_s` | Inter | 12.5 / 16 | 500 | +0.01em | Badges (zoom %), captions, shortcut hints |

Rule of thumb: **serif speaks, sans works.** Never use the serif for URLs or controls.

## 4. Layout & metrics (logical px)

```
┌─────────────────────────────────────────────────────────────────────┐
│ chrome  ▏tab▕ ▏ACTIVE TAB ▕ ▏tab▕  +                                │ 44  tab strip
├─────────────────────────────────────────────────────────────────────┤
│ raised  ←  →  ⟳   ( 🔒 example.com/path…                ☆ )   ⋯    │ 52  toolbar
├──────────────────────────── 1px border ─────────────────────────────┤
│                                                                     │
│                      WebView2 content area                          │
│                                                                     │
└─────────────────────────────────────────────────────────────────────┘
```

| Metric | Value |
|---|---|
| Tab strip height | 44 (tabs 36 tall, top padding 8, bottom 0) |
| Toolbar height | 52; horizontal padding 10; gap between items 4 |
| Toolbar bottom border | 1px `border` (separates chrome from page) |
| Content area | everything below; GPUI draws nothing over it (ADR-004) |
| Radius scale | 6 (small: close button) · 9 (buttons, tabs hover) · 12 (tabs top corners, menus, cards) · full (omnibox pill) |
| Spacing scale | 2, 4, 6, 8, 12, 16, 24, 32, 48, 64 |
| Icon sizes | 14 (in-tab close), 16 (omnibox, menus), 18 (toolbar) |
| Min window | 480 × 320 (unchanged) |

The tab strip *is* the title bar (ADR-005): empty strip space drags the window, and the window
controls are **colored circles** (macOS/Linux style, not the Windows caption buttons):
- Close `#FF5F57`, Minimize `#FEBC2E`, Maximize `#28C840` (same in both themes; `Palette::control_*`).
- Plain 14px circles (no glyph inside) in 20px hit boxes, 2px apart, 12px padding at the group's
  ends, vertically centered in the strip. The circle under the pointer darkens slightly.
- Circles turn `border_strong` grey while the window is not active; hovering shows the color.
- Default position: right end, order Minimize, Maximize, Close. `window_controls::SIDE` moves the
  group to the left end (macOS order: Close, Minimize, Maximize).

## 5. Components

### Tab
- Width: flexible, **min 72, max 232**; pinned tab 44 (icon only). Height 36.
- Padding: 12 left, 8 right. Favicon 16 → gap 8 → title (`ui_m`, single line, ellipsis) →
  close button.
- **Inactive:** no background, title `text_2`. Separator: 1px × 18 `border_strong` between two
  inactive, non-hovered tabs (hidden next to hovered/active tabs).
- **Hover (inactive):** background `hover`, inset 3px top/sides, radius 9; title `text`.
- **Active:** background `raised`, top corners radius 12, bottom square — it visually *joins the
  toolbar*. Title `text`, weight 500.
- **Close button:** 22×22, radius 6, icon `x` 14 `text_2`; shown on active and hovered tabs only
  (always on active); hover background `hover`, icon `text`.
- **Loading:** favicon slot shows a 14px spinner (`loader-circle`, `accent`, rotating 0.9s linear).
- **Crashed:** favicon slot shows `circle-alert` in `danger`.
- **New tab button (+):** 30×30, radius 9, icon `plus` 16 `text_2`, 6px after the last tab.

### Toolbar buttons (Back, Forward, Reload/Stop, Menu)
- 34×34, radius 9, icon 18, stroke 1.6.
- Rest: icon `text_2`. Hover: bg `hover`, icon `text`. Pressed: bg `press`. Disabled: icon
  `text_3` at 55% opacity, no hover.
- Reload ⟷ Stop (`rotate-cw` ⟷ `x`) swaps instantly with loading state.

### Omnibox
- Pill: height 38, radius 19, bg `field`, 1px `border`; flexes to fill the toolbar.
- Left: 12 padding, site icon 16 (`lock` for https, `info` otherwise, `text_3`), gap 8.
- **Unfocused text** (`ui_l`): show URL without `https://` and without trailing `/`; **host in
  `text`, the rest in `text_3`**. Empty → placeholder "Search or enter address" in `text_3`.
- **Focused:** bg `field_focus`, border 1px `accent`, plus a 3px `accent_soft` halo (outside
  ring); full URL shown and fully selected; caret `accent`.
- Right side (later phases): zoom badge pill (`ui_s`, bg `hover`, 20 tall, radius full), star
  icon 16. 12 right padding.
- Loading progress (nice-to-have): 2px `accent` line along the toolbar's bottom border.

### Popups (menus, omnibox suggestions, tab context menu) — separate windows per ADR-004
- bg `popover`, radius 12, 1px `border`, shadow `0 12 32 shadow` + `0 2 6 shadow` (half alpha),
  padding 6.
- Row: height 36, radius 8, padding 0 10, `ui_m`; icon 16 `text_2` + gap 10. Hover: `hover`.
  Keyboard-selected: `accent_soft` background. Shortcut hint right-aligned `ui_s` `text_3`.
- Suggestion row: icon · title (`text`) · " — " · URL (`text_3`), single line.

### Omnibox suggestions (issue #1, 2026-12-04)
- **One panel with the omnibox.** While the list is open the pill becomes its top: radius 12 at
  the top, square bottom corners, 1px `border` (no `accent` border, no halo). The list continues
  straight down at the pill's exact width: bg `field_focus`, 1px `border` on the sides and bottom,
  bottom corners 8 (Windows 11 rounds the window; square on Windows 10). Its window starts 8px up
  inside the pill's bottom padding and paints the pill there, so the join has no seam; a 1px
  `border` line inset 12 separates the pill from the rows. No shadow (the popup window is opaque).
- **First row = what Enter does with the text as typed:** `search` icon · text (`text`) · " — Search
  with <engine>" (`ui_s`, `text_3`), or `globe` icon · " — Open address" when the text is an
  address. It is shown selected (`accent_soft`) until the arrow keys pick a match, and stays even
  when nothing matches.
- **Matches** follow (8 at most): the typed words are semibold in the title, and semibold in
  `text_2` in the URL.
- Rows are 36 tall with a 4px gap between them and the panel's 6px padding around them, so the
  highlight (radius 8) has even room on every side and never touches the next row.
- Separators: 1px `border`, margin 6 0.

### Bars below the toolbar (find, permission, download — P3/P6/P7)
- Height 44, bg `raised`, 1px `border` bottom, padding 0 12, `ui_m`. They push the content area
  down (never overlay it).

### Internal pages (new tab, history, bookmarks, settings, crash/error) — drawn by GPUI
- Background `raised`; content column max-width 720, centered; top padding 64.
- Page title `display_l`; intro `lede` in `text_2`; body `body_serif`; controls in Inter.
- **New tab page:** greeting headline `display_xl` (e.g. "Where to next?"), 40 below it a search
  pill (height 56, radius 28, `field`, `ui_l` at 17px), then a "Top sites" row of cards:
  136×112, radius 12, bg `field`, 1px `border`; favicon 24 + site name in Newsreader 16.
- **Crash page:** `title` "This page stopped working." + `body_serif` explanation in `text_2` +
  primary button "Reload" (bg `accent`, text `on_accent`, height 38, radius 19, padding 0 18).

## 6. Icons
- **Lucide** icon set (ISC license), stroke width **1.6** (thinner than Lucide's default 2 — more
  editorial). Monochrome, tinted with the current text color.
- Needed now: `arrow-left`, `arrow-right`, `rotate-cw`, `x`, `plus`, `ellipsis`, `lock`, `info`,
  `loader-circle`, `circle-alert`, `circle-x`, `search`, `globe` (favicon fallback), `star`.
- Files in `assets/icons/<name>.svg`. Also serve them under the paths gpui-component expects
  (`icons/close.svg` → `x`, `icons/loader.svg` → `loader-circle`, `icons/circle-x.svg`) so its
  widgets match.

## 7. Motion
- Hover/press background: 100 ms ease-out. Focus ring: instant.
- Tab open/close width: 140 ms ease-out (nice-to-have; skipping it is acceptable for speed).
- Spinner: 0.9 s linear rotation.
- Nothing animates longer than 200 ms; no bounce, no slide-ins. Speed is part of the look.

## 8. Implementation notes (GPUI / gpui-component 0.5.1)
- **Tokens in code:** `crates/ui/src/theme.rs` — `Palette` struct with the §2 tokens as `Hsla`,
  `Palette::PAPER` / `Palette::INK`, plus `metrics` constants (§4) and `type_scale` constants (§3).
  Store the active palette as a GPUI global so views read `cx.palette()` (small extension trait).
- **Colors:** `gpui::rgb(0xF7F4ED).into()`; alpha tokens via `gpui::rgba(0x1F1D1A0F)` (0x0F ≈ 6%).
- **Fonts:** bundle `Newsreader` and `Inter` variable TTFs (from the Google Fonts GitHub repos)
  in `assets/fonts/` with their `OFL.txt`; load at startup with
  `cx.text_system().add_fonts(vec![Cow::Borrowed(include_bytes!(…))])` before opening the window.
  Use family names `"Newsreader"` and `"Inter"` in `.font_family(..)`. Expected cost ≈ 1–1.5 MB of
  binary size (fits the 20 MB budget). Verify the variable fonts render weights correctly in GPUI;
  if not, bundle static Regular/Medium instances instead.
- **gpui-component theme mapping** (so its Input, Spinner, menus match). Apply after
  `gpui_component::init` and **again after every `Theme::sync_system_appearance` / `Theme::change`**,
  because those reset colors:

  | gpui-component field | Token |
  |---|---|
  | `background` | `raised` |
  | `foreground` | `text` |
  | `border`, `input` | `border` |
  | `muted` | `chrome` |
  | `muted_foreground` | `text_2` |
  | `accent` (gpui-component's hover bg) | `hover` |
  | `accent_foreground` | `text` |
  | `primary` / `primary_hover` / `primary_active` | `accent` / accent 8% lighter / 8% darker |
  | `primary_foreground` | `on_accent` |
  | `ring`, `caret`, `link`, `progress_bar` | `accent` |
  | `selection`, `list_active` | `accent_soft` |
  | `popover` / `popover_foreground` | `popover` / `text` |
  | `list_hover` | `hover` |
  | `tab_bar`, `title_bar` | `chrome` |
  | `tab` / `tab_foreground` | `chrome` / `text_2` |
  | `tab_active` / `tab_active_foreground` | `raised` / `text` |
  | `danger` | `danger` |
  | `scrollbar_thumb` | `border_strong` |
  | `font_family` / `font_size` | `"Inter"` / 14 |
  | `radius` / `radius_lg` | 9 / 12 |

## 9. Later (not now)
- **Compact density** setting: tab strip 36, toolbar 44, omnibox 32, `ui_m` 13, `ui_l` 14.
- **Sepia** reading variant for reader mode (P10) reusing Paper tokens with Newsreader body text.
- Accent color choice in settings (green default; terracotta `#B4532F` / ink blue `#2B4C7E`).
