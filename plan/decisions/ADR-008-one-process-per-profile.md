# ADR-008: One process per profile, and one for private browsing

- **Status:** Accepted (2026-12-02, P6)

## Context
P6 adds profiles and private windows. In the app, the database, bookmarks model, saved session, site
zoom and the theme are process-wide globals, and every window assumes there is exactly one of each.
Making them all per window would touch nearly every part of the app, and a private window also needs
a different (dark) palette while normal windows keep theirs.

## Decision
A process shows **one profile**, normal or private:
- `inkr.exe --profile <id>` opens that profile (`Default` without the flag);
  `inkr.exe --profile <id> --private` opens a private window of it.
- The profile menu and Ctrl+Shift+N start the executable again with those flags.
- Windows of one process share its `EngineHost` settings, database and models, as before.
- A private process uses InPrivate controllers, writes no history, session, zoom or site settings,
  and uses a dark palette.
- The first process of a profile holds a lock file in its folder. A second one for the same profile
  works normally but neither restores nor saves the session, so the two never overwrite each other.

## Consequences
- Profiles and private browsing are isolated without any per-window plumbing, and a crash in one
  does not take the others down.
- Opening another profile costs a process start (about half a second) and its own GPUI memory.
- There is no communication between processes: picking an already open profile opens one more window
  of it in a new process rather than reusing the first.
- Differs from the plan's "`EngineHost` per profile inside one process"; the observable behaviour
  (separate logins, separate data) is the same.
