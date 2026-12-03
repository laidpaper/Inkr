# P6 — Privacy, Ad-Blocking, Profiles

**Goal:** Built-in ad/tracker blocking with near-zero overhead, multiple profiles, private
windows, clear browsing data.

## Tasks

### 6.1 Ad-block engine
- [x] Module `engine::blocker` (or crate `crates/blocker`) wrapping Brave's `adblock` crate.
- [x] Filter lists: EasyList + EasyPrivacy (+ optional uBlock filters). **Download at runtime**
      on first run and weekly (avoid bundling GPL/CC-BY-SA lists in the binary). Store in
      `%LOCALAPPDATA%\Inkr\filters\`.
- [x] Compile lists on a background thread; cache the serialized engine
      (`Engine::serialize`) to disk so later startups load in milliseconds.
- [x] Until lists are ready, don't block requests (fail-open), log it.

### 6.2 Network blocking
- [x] `AddWebResourceRequestedFilter("*", COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)` per page
      (or `AddWebResourceRequestedFilterWithRequestSourceKinds` on newer runtimes to include
      iframes/workers).
- [x] In `WebResourceRequested`: build `adblock::request::Request` from url, source url
      (current page url), resource type (map `COREWEBVIEW2_WEB_RESOURCE_CONTEXT_*`); if
      `matched` and not exception → `put_Response(env.CreateWebResourceResponse(None, 403, "Blocked", ""))`.
- [x] Count blocked requests per tab → `EngineEvent::BlockedCountChanged(u32)`; show a shield
      badge in the omnibox.
- [x] **Measure** page-load overhead on a heavy site with and without the filter (WebResourceRequested
      has a cost). Must be < 5% slower or find optimizations (e.g. skip first-party
      document requests early).
      _Measured with the real lists (`notes/perf.md`): +3.1 % on a local page of 300 scripts, and a
      real news site loads faster with blocking than without._

### 6.3 Cosmetic filtering
- [x] On `NavigationStarting`/`DOMContentLoaded`, get cosmetic resources for the URL
      (`url_cosmetic_resources`) and inject CSS hiding rules + scriptlets via
      `AddScriptToExecuteOnDocumentCreated` / `ExecuteScript`.
      _Scriptlets are uBlock Origin's, see `decisions/ADR-009`._
- [x] Generic hide rules: inject a small script that collects class/id names and asks Rust via
      `postMessage` → `hidden_class_id_selectors` → returns CSS. (Can be a follow-up.)

### 6.4 Per-site controls
- [x] Shield popup (ADR-004 popup window): blocked count, toggle "Block on this site"
      (persist in `site_settings.adblock_enabled`), reload on change.
- [x] Added 2026-12-03: a switch for blocking as a whole ("Block ads and trackers" in the browser
      menu; the shield offers to switch it back on).

### 6.5 Profiles
- [x] A profile = its own user data folder + its own SQLite DB + settings.
- [x] `EngineHost` per profile (windows of the same profile share it).
      _One process per profile instead: `decisions/ADR-008`._
- [x] Profile picker in menu; window title/tab strip shows profile color.
      _The color is a chip in the toolbar; the title names the profile._

### 6.6 Private windows
- [x] Ctrl+Shift+N → window with controllers created with
      `ICoreWebView2ControllerOptions::put_IsInPrivateModeEnabled(true)`
      (`CreateCoreWebView2ControllerWithOptions`, ICoreWebView2Environment10).
- [x] No history/session writes from private windows. Distinct dark chrome color.

### 6.7 Clear browsing data
- [x] Dialog: time range + kinds (history, cookies & site data, cache, downloads list).
      _A page, `inkr://clear-data` (Ctrl+Shift+Delete), not a dialog._
- [x] Engine side: `ICoreWebView2Profile2::ClearBrowsingDataInTimeRange` with the matching
      `COREWEBVIEW2_BROWSING_DATA_KINDS`. Our side: delete from SQLite.

### 6.8 Privacy defaults
- [x] Our app sends no telemetry. Document it. _(`PRIVACY.md`)_
- [x] Consider disabling SmartScreen? **No** — keep it on (safety); make it a setting only.
      _Left on; the setting itself waits for the settings page (P8)._
- [x] Tracking-param stripping on navigation (`utm_*`, `fbclid`, `gclid`) — optional setting.

### 6.9 Browser extensions (added 2026-12-03)
- [x] `inkr://extensions`: add from a `.zip` or folder, switch, remove, open settings
      (`decisions/ADR-010`); an ad-blocking extension replaces Inkr's own blocking while on.

## Acceptance
- [x] Ad-heavy news site loads with ads blocked; shield shows count; toggling off shows ads.
- [x] Second launch loads filter engine from cache (< 50 ms, logged).
- [x] Two profiles have separate logins (sign in to a site in one, not logged in in the other).
- [x] Private window leaves no history entries and no cookies after closing.
