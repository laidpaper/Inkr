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

## Checking Windows code from Linux
`cargo check`/`clippy --target x86_64-pc-windows-msvc` works in a Linux container (for example,
a cloud session) with `rustup target add x86_64-pc-windows-msvc`. Nothing is linked, so the C
code of build scripts (ring, stacker, tree-sitter) only has to compile: point
`CC_x86_64_pc_windows_msvc` / `CXX_…` at a wrapper that runs `clang --target=x86_64-w64-mingw32`
(drop the `--target` cc-rs passes), set `AR_x86_64_pc_windows_msvc=llvm-ar`, and install the
mingw-w64 headers (`apt-get install mingw-w64-x86-64-dev`). It cannot run the app.
