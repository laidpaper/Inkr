# ADR-009: Where the scriptlets come from

- **Status:** Proposed (2026-12-03) — needs the user's decision before anything is downloaded

## Context
Scriptlet rules (`##+js(name, …)`) name small JavaScript functions that run inside the page before
its own scripts. The engine side is built and tested with a local resource file
(`filters/resources.json`, `adblock`'s format). Nothing ships or fetches real ones.

What was found:
- `brave/adblock-resources` publishes a built `dist/resources.json`, but it holds Brave's own 34
  resources, not uBlock Origin's scriptlets (`set-constant`, `json-prune`, …).
- uBlock Origin keeps its scriptlets as ES modules (`src/js/resources/`, 32 files, GPL-3.0) that
  register themselves in a `builtinScriptlets` array. No ready-made file in `adblock`'s format was
  found, and the crate's own assembler reads only the old format.
- The rules that use them are mostly in uBlock's own lists (`uAssets` `filters.txt` ≈ 450 KB,
  `quick-fixes.txt` ≈ 80 KB), not in EasyList.

## Proposal
- Download uBlock Origin's scriptlet modules **at a pinned release tag** (not `master`) at run time,
  as the lists are, so nothing GPL is bundled.
- Turn them into `resources.json` once per download by loading the modules in a page of our own that
  is never shown and reads each registered function's source.
- Add uBlock's two lists. Give them no "trusted" permission at first, so `trusted-*` scriptlets
  (which can set cookies or rewrite responses) stay off.

## Consequences
- Code written by others runs in the pages the user visits. Pinning the tag means it changes only
  when Inkr does.
- Video-ad blocking on large sites depends on frequently updated rules and may need the trusted
  scriptlets; without them expect less than uBlock Origin itself achieves.
