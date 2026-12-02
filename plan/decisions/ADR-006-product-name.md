# ADR-006: The product is called Inkr

- **Status:** Accepted (2026-12-02)

## Context
"V-Browser" was a placeholder. "Quill" was rejected (it is a rich-text editor framework); Oxide,
Verd and Kelm were weighed; the user chose **Inkr**.

## Decision
- Display name **Inkr** (window title, installer, docs). Binary `inkr.exe`.
- Cargo packages `inkr-core`, `inkr-engine`, `inkr-ui` (library crates `inkr_core`, …); the
  application package stays `app`, with the binary `inkr`.
- Data lives in `%LOCALAPPDATA%\Inkr` (profile and logs). On the first run, an existing
  `%LOCALAPPDATA%\VBrowser` is moved there if `Inkr` does not exist yet
  (`move_old_profile` in `browser_window.rs`); an old folder that turns up later is left alone.
- Environment variables for scripted runs: `INKR_TEST_COMMANDS`, `INKR_THEME`, `INKR_LIFECYCLE`,
  `INKR_BROWSER_ARGS`.
- The repository folder was renamed too: it moved from `E:DevProject-browser` to `E:Devaidpaperinkr` on 2026-12-02 (laidpaper is the user's organisation folder).

## Not checked
Availability of the name (domains, GitHub, crates.io, trademarks) was **not** checked. Check before
publishing anything under it (P8 packaging at the latest).

## Consequences
Notes and phase files were rewritten with the new name; where they say `inkr.exe` or `Inkr` for the
time before the rename, that is the same program.
