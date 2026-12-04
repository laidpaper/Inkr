# Issue #1: the suggestion list took the keyboard and stayed behind when the window moved

GitHub issue laidpaper/Inkr#1, branch `fix/1-search-engine-content-lost-control`.

## What was wrong
- **Keyboard lost on the second letter.** The list opens without activation
  (`engine::show_without_activating`, P5 5.6). But each new letter that changed the number of rows
  resized it with GPUI's `Window::resize`, and on Windows that calls `SetWindowPos` **without
  `SWP_NOACTIVATE`** (gpui 0.2.2, `platform/windows/window.rs`, `resize`). `WS_EX_NOACTIVATE` only
  stops activation by a click, not by `SetWindowPos`, so the popup became the active window: the
  window-control circles turned grey and typing went nowhere. The first letter opened the list
  without trouble, which is why typing "A" then "B" showed it.
- **The orphaned list.** The address bar's blur in the 500 ms after opening was ignored (the
  "grace" for a blur caused by the popup opening), so the blur that came with the stolen
  activation never closed the list. Nothing moved the popup with the browser window either: an
  owned window stays above its owner but does not move with it.
- The smoke test did not see it: `TypeText` posts `WM_CHAR` to the browser window, which arrives
  whether the window is active or not. That may also be the "first Enter lost about one run in six"
  from the P5 notes.

## What changed
- `engine::place_without_activating` moves and sizes a popup with `SWP_NOACTIVATE | SWP_NOZORDER`.
  Never call GPUI's `resize` (or anything else that calls `SetWindowPos` without `SWP_NOACTIVATE`)
  on a popup that must not take the keyboard.
- The list is placed again (position and size) when its rows change, when it finishes opening,
  and when the browser window moves or changes size (`observe_window_bounds`, then once more on the
  next frame, when the address bar's new width is laid out). It closes if the window goes to
  another display, since it was laid out for the old display's scale.
- It closes when the browser window goes to the background. A blur in the grace period is looked
  at again once the period is over, instead of being dropped.
- `p5-smoke.ps1` checks that the browser window is still the active one after the list narrows
  (via `GetGUIThreadInfo`), and that the list follows the window when it is moved.

## The new look (asked for in the same issue)
The user chose an attached dropdown at the address bar's width, a first row for the text as
typed, and bold matches (design-spec "Omnibox suggestions"). How it is built, since the popup
window is opaque (no transparency with DirectComposition off, see P3 findings):
- `Omnibox::set_suggestions_open` re-renders the pill with square bottom corners and the plain
  border while the list is open.
- The list's window starts `suggestion_list::OVERLAP` (8) px up inside the pill and paints the
  pill's background and side borders there. `engine::round_popup_corners` asks Windows 11 for
  rounded corners (`DWMWCP_ROUND`, 8 px, no DWM border): the top rounding falls over the pill and
  does not show; the bottom corners match the list's own `rounded_b(8)`.
- The list now opens for any text (the first row is always there), so `p5-smoke` clicks the first
  match lower down and expects the list to stay open with no matches. The address bar's
  right-click menu closes the list first.
- Found in the first Windows build (823808f): the list sat ~20 px right of the address bar and
  its right and bottom padding were cut off. GPUI's borderless windows keep Windows' invisible
  resize frame outside their client area (`get_client_area_insets`: the frame thickness on the
  left, right and bottom, ~1 px on top on Windows 11), and GPUI adds it back when it places a
  window itself (`calculate_window_rect`). Our own `SetWindowPos` gave the client rectangle as the
  window rectangle. `engine::popup` now measures the insets (`GetWindowRect` against the client
  rect) and grows the window rectangle by them.
- Not done: a shadow under the panel (needs a transparent window or a DWM frame), and the other
  popups (menus) still have square corners; `round_popup_corners` could give them rounded ones.

## Checking Windows code from Linux
`cargo check`/`clippy --target x86_64-pc-windows-msvc` works in a Linux container (for example,
a cloud session) with `rustup target add x86_64-pc-windows-msvc`. Nothing is linked, so the C
code of build scripts (ring, stacker, tree-sitter) only has to compile: point
`CC_x86_64_pc_windows_msvc` / `CXX_…` at a wrapper that runs `clang --target=x86_64-w64-mingw32`
(drop the `--target` cc-rs passes), set `AR_x86_64_pc_windows_msvc=llvm-ar`, and install the
mingw-w64 headers (`apt-get install mingw-w64-x86-64-dev`). It cannot run the app.
