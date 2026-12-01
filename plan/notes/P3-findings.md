# P3 findings

## 3.1 Shortcuts while the page has focus (2026-12-01)

**Symptom (user report):** Ctrl shortcuts worked only sometimes; clicking somewhere "fixed" them.
**Cause:** a page is a separate child window; while it has Win32 focus GPUI never receives keys.
Clicking the toolbar/address bar returns focus to the app (`EngineHost::release_focus`). P2 made it
much easier to hit, because switching or closing a tab hands focus to the new tab's page.

**Fix:** each page registers `AcceleratorKeyPressed`; the engine looks the key up in the one
shortcut table (`ShortcutKey::from_key_press`), marks it handled and sends
`EngineEvent::Shortcut`; the app dispatches the same action the GPUI keymap would
(`keymap::action_for`).

**Deviation from the architecture doc:** it listed F5, Ctrl+R, Alt+Left/Right, zoom, F12 and Ctrl+F
among the keys to intercept. Only commands the *app* has to carry out are taken from the page (new/
close/reopen tab, address bar, tab switching, F11). Reload, hard reload, back, forward, zoom, find
and DevTools already work natively in the focused page, and intercepting them before the app
implements them would break them (and plain reload would lose Ctrl+F5's cache bypass). Add keys to
`intercept_in_page` as the app takes them over (3.3–3.5).

- Modifiers must match exactly, so AltGr (Ctrl+Alt) typing never triggers a Ctrl shortcut.
- Auto-repeat is swallowed but ignored for new/close/reopen tab and F11.
- Punctuation keys assume a US layout (`=`, `-`).

**Verified:** `scripts/shortcut-smoke.ps1` posts F6 to the web view's child window
(`Chrome_WidgetWin_1`): the engine forwards it, the address bar takes focus and typing navigates.
Unit tests cover the key matching (every table keystroke is producible from a key press) and that
everything intercepted has an action. `scripts/tabs-smoke.ps1` still passes (23 checks).
**Not verified:** Ctrl/Alt/Shift combinations (posted messages cannot hold modifiers), F11 (would
move the window onto a real screen), non-US keyboard layouts.
