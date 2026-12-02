# ADR-007: How ad blocking is wired

- **Status:** Accepted (2026-12-02, P6)

## Context
P6 needs network and cosmetic blocking with Brave's `adblock` crate. The engine crate owns all COM
code and runs on the GPUI main thread; compiling EasyList takes long enough to need a background
thread; the lists must not be bundled (licences) and have to be downloaded.

## Decision
- **New crate `crates/blocker` (`inkr-blocker`)**, with no GPUI or Windows code, so list handling and
  matching are unit-tested. It owns one background thread: load the cached engine, download lists
  that are missing or older than a week, recompile, cache.
- `adblock` is used **without its `single-thread` feature**, so the compiled engine is `Send + Sync`:
  the thread builds it and swaps it into a `RwLock` the main thread reads. No engine yet means
  nothing is blocked (fail-open).
- **The engine sees only a trait**, `inkr_core::PageFilter` (should this request be blocked, which
  script hides elements, should this navigation be rewritten). The app implements it from the
  blocker plus the profile's choices (sites with blocking off, tracking-parameter stripping). So
  `engine` does not depend on `adblock`.
- **Downloads use `ureq` with the Windows TLS stack** (`native-tls`) and the system's certificate
  store, instead of bundling a TLS library and root list.

## Consequences
- A request costs one `RwLock` read and one match on the main thread (the overhead is measured in
  `notes/perf.md`).
- One compiled engine is shared by every window and profile of a process; what differs per profile
  lives in the app's `PageFilter`.
- Scriptlets (`##+js(...)`) and `$redirect` need uBlock's resource files, which are not downloaded;
  generic element hiding by class/id is not done yet (`backlog.md`).
