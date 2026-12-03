# ADR-011: Downloads, permissions, certificate errors, sign-in prompts and popups

- **Status:** Accepted (2026-12-03, P7)

## Context
P7 replaces WebView2's own download flyout and permission prompts. WebView2 raises each of these as
an event whose answer can be put off with a *deferral*, while our UI learns of them through the
`TabEvent` channel and answers later. Nothing GPUI draws may overlap the page (ADR-004).

## Decisions

### Asking and answering
The engine takes a deferral, keeps the COM objects in a table on the main thread under a number of
its own, and sends plain data (in `core`) with that number. The app answers with the number. A
request whose page navigates away or closes is answered "no" and forgotten. COM objects never leave
`crates/engine/src/webview2/`.

### Downloads
- A bar **below** the page (it shrinks the content area) shows the newest download; `inkr://downloads`
  (Ctrl+J) lists them all. No popup window, no flyout.
- The app chooses the path: the system's Downloads folder, with ` (1)`, ` (2)`… added to a taken
  name. "Ask where to save downloads" (a switch in the browser menu until P8 has settings) shows the
  system's save dialog instead.
- The list is kept in a `downloads` table; private windows keep it in memory only. A download still
  running when the browser ends is shown as interrupted.
- A tab with a running download is neither suspended nor discarded.

### Permissions
- A bar **above** the page asks, one request at a time per tab: Allow, Block, or close (no for now,
  nothing remembered).
- Our `site_permissions` table is the only memory: the engine is told not to save the answer in its
  profile. Private windows remember in memory only.
- Camera, microphone, location, notifications, clipboard reading, several automatic downloads,
  sensors, file editing, local fonts, MIDI and window placement are asked about. Anything else keeps
  WebView2's behaviour.
- The icon left of the address opens a menu: whether the connection is secure, the site's
  permissions (each click goes Ask → Allow → Block), and "Clear site data". A menu rather than a
  panel of toggles: it is the popup we already have.

### Certificate errors
The engine refuses the request and reports it. When it was the page itself, the app hides the page
and draws its own warning in its place: "Go back" (the default) or "Proceed (unsafe)". Proceeding
records the host for this run and loads the address again; the engine then allows that host. The
address bar keeps saying "not secure" for it. Nothing is stored on disk.

### Sign-in prompts (HTTP authentication)
The plan says "GPUI popup". Instead the form is drawn **in place of the page**, which is hidden
meanwhile (as for a crashed page): it belongs to one tab, stays while the user looks something up in
another window, and needs no popup focus handling. What is typed is handed to the engine and
dropped; it is never logged or stored.

### Popups
A new window asked for **without a user gesture** is not opened. A bar above the page says so, with
"Open" and "Always allow on this site" (stored as the `popups` permission). Requests from a click or
key press open a tab as before.

### JavaScript dialogs, file pickers, notifications
WebView2's own, unchanged.

## Consequences
- Answers can arrive for requests that no longer exist; the engine ignores unknown numbers.
- Scripted pages that open windows without a gesture now need the user to allow them, as in other
  browsers.
