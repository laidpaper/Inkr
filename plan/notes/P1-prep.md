# P1 prep — APIs already checked (gpui 0.2.2, gpui-component 0.5.1)

Checked in the crate sources under `~/.cargo/registry/src/` on 2026-11-27. Saves re-research.

## Text input (omnibox)
- `gpui_component::input::{InputState, Input, InputEvent}`.
- `InputState::new(window, cx)` (builder: `.placeholder("…")`), held as `Entity<InputState>`;
  render with `Input::new(&state)` (`.h(..)`, `.appearance(bool)`, `.bordered(bool)`,
  `.cleanable(bool)`, `.prefix(..)`, `.suffix(..)`).
- Events (`cx.subscribe_in(&state, window, …)`): `InputEvent::Change`,
  `InputEvent::PressEnter { secondary }`, `InputEvent::Focus`, `InputEvent::Blur`.
- `state.set_value(text, window, cx)` (cursor goes to end), `state.value() -> SharedString`,
  `state.focus(window, cx)`.
- Actions are public in `gpui_component::input` (e.g. `SelectAll`, `Escape`). Select-all after
  focusing: `window.dispatch_action(Box::new(SelectAll), cx)`.
- `Escape` inside the input **propagates** (unless `clean_on_escape`), so a parent can handle
  `.on_action(|_: &gpui_component::input::Escape, …| …)` to restore the URL and blur.
- Input key bindings use key context `"Input"`.

## Theme
- `gpui_component::Theme::sync_system_appearance(Some(window), cx)` — call at startup and from
  `cx.observe_window_appearance(window, …)` to follow Windows light/dark.
- `Theme::change(mode, Some(window), cx)` for a manual switch later.
- Colors via `cx.theme()` (`ActiveTheme`): `background`, `foreground`, `border`, `popover`, …

## Icons
- gpui-component icons are SVGs looked up by path (`IconName::ArrowLeft` → `"icons/arrow-left.svg"`)
  from the app's `AssetSource`. **Nothing is bundled** in 0.5.1 — provide them yourself.
- Plan: `assets/icons/*.svg` + a small `AssetSource` impl using `include_bytes!`, registered with
  `Application::new().with_assets(Assets)`. Serve the same paths gpui-component uses
  (`icons/arrow-left.svg`, `icons/arrow-right.svg`, `icons/close.svg`, `icons/plus.svg`,
  `icons/ellipsis.svg`, `icons/loader.svg`, `icons/circle-x.svg`) so its widgets (`Spinner` uses
  `icons/loader.svg`, cleanable `Input` uses `icons/circle-x.svg`) work too. Add a reload icon
  under our own name via a custom `IconNamed` enum.
- `Icon::new(impl Into<Icon>)`; implement `gpui_component::IconNamed` for a custom enum.

## GPUI window APIs
- `window.set_window_title(&str)`, `window.appearance()`, `window.toggle_fullscreen()`,
  `window.dispatch_action(Box<dyn Action>, cx)`, `cx.observe_window_appearance(window, …)`.
- Assets: `gpui::AssetSource { fn load(&self, path) -> Result<Option<Cow<'static, [u8]>>>; fn list(&self, path) -> Result<Vec<SharedString>> }`.

## Design notes from the P1 start
- `EngineEvent` must move to `core` first (review finding P0R1).
- Focus: when the WebView2 child HWND has focus, clicking GPUI's omnibox may not move Win32
  focus. Add `EngineHost::release_focus()` (`SetFocus(parent_hwnd)`, needs `windows` feature
  `Win32_UI_Input_KeyboardAndMouse`) and call it on `InputEvent::Focus`. Also register the
  controller's `GotFocus` event → `EngineEvent::PageFocused` so the app can blur the omnibox.
- P1 keeps a single WebView2 page; switching tabs in the model can temporarily navigate that page
  to the tab's URL. Real per-tab pages arrive in P2.
