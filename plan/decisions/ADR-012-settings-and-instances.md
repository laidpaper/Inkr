# ADR-012: Settings, and one running process per profile

- **Status:** Accepted (2026-12-04, P8)

## Settings
- `core::settings::Settings` (serde, every field with a default, unknown fields ignored) stored as
  JSON under `kv` "settings", per profile. One GPUI model (`app::settings`) that windows observe.
- Switches that already had a home keep it (ad blocking, link trackers, asking where to save); the
  page drives the same code as the browser menu, so there is one source for each.
- A private process shows the settings and changes none (ADR-008: it writes no settings).
- The old `kv` "startup" value had no way to be set and is replaced.

## One process per profile
ADR-008 let a second process of a profile run beside the first. P8 wants links from other programs
to open as tabs of the running browser, so now:
- The first normal process of a profile listens on a named pipe named after its data folder (so a
  scripted run never meets the user's browser). Windows code stays in `engine`.
- A later normal start of that profile sends its addresses (or "open a window") down the pipe, lets
  that process take the foreground, and exits. If nothing answers, it starts as before.
- Private processes neither listen nor forward.
- Only web and file addresses are accepted from the command line and the pipe.
