//! Maps `core`'s shortcut table onto GPUI actions. The same mapping serves both routes: the GPUI
//! keymap (when the app has keyboard focus) and shortcuts the engine forwards from a focused page,
//! so the two cannot drift apart.

use gpui::{Action, App, DummyKeyboardMapper, KeyBinding};
use inkr_core::{ShortcutKey, SHORTCUT_BINDINGS};

use crate::actions as a;

pub fn bind(cx: &mut App) {
    cx.bind_keys(bindings());
}

/// One `KeyBinding` per (command, keystroke) for every command that has an action.
pub fn bindings() -> Vec<KeyBinding> {
    let mut out = Vec::new();
    for (key, strokes) in SHORTCUT_BINDINGS {
        for stroke in *strokes {
            let Some(action) = action_for(*key) else {
                continue;
            };
            match KeyBinding::load(stroke, action, None, false, None, &DummyKeyboardMapper) {
                Ok(binding) => out.push(binding),
                Err(e) => tracing::error!(%stroke, error = %e, "unparsable shortcut"),
            }
        }
    }
    out
}

/// The action that carries out `key`. `None` only for a tab number no keystroke has.
pub fn action_for(key: ShortcutKey) -> Option<Box<dyn Action>> {
    use ShortcutKey as K;
    Some(match key {
        K::NewTab => Box::new(a::NewTab),
        K::CloseTab => Box::new(a::CloseTab),
        K::ReopenTab => Box::new(a::ReopenTab),
        K::FocusOmnibox => Box::new(a::FocusOmnibox),
        K::NextTab => Box::new(a::NextTab),
        K::PrevTab => Box::new(a::PrevTab),
        K::LastTab => Box::new(a::LastTab),
        K::SelectTab(1) => Box::new(a::SelectTab1),
        K::SelectTab(2) => Box::new(a::SelectTab2),
        K::SelectTab(3) => Box::new(a::SelectTab3),
        K::SelectTab(4) => Box::new(a::SelectTab4),
        K::SelectTab(5) => Box::new(a::SelectTab5),
        K::SelectTab(6) => Box::new(a::SelectTab6),
        K::SelectTab(7) => Box::new(a::SelectTab7),
        K::SelectTab(8) => Box::new(a::SelectTab8),
        K::Reload => Box::new(a::Reload),
        K::HardReload => Box::new(a::HardReload),
        K::Back => Box::new(a::GoBack),
        K::Forward => Box::new(a::GoForward),
        K::ZoomIn => Box::new(a::ZoomIn),
        K::ZoomOut => Box::new(a::ZoomOut),
        K::ZoomReset => Box::new(a::ZoomReset),
        K::Find => Box::new(a::Find),
        K::DevTools => Box::new(a::OpenDevTools),
        K::Print => Box::new(a::Print),
        K::ViewSource => Box::new(a::ViewSource),
        K::History => Box::new(a::OpenHistory),
        K::Bookmark => Box::new(a::BookmarkPage),
        K::ToggleBookmarksBar => Box::new(a::ToggleBookmarksBar),
        K::BookmarkManager => Box::new(a::OpenBookmarkManager),
        K::Fullscreen => Box::new(a::ToggleFullscreen),
        K::NewWindow => Box::new(a::NewWindow),
        K::NewPrivateWindow => Box::new(a::NewPrivateWindow),
        K::ClearData => Box::new(a::OpenClearData),
        K::Settings => Box::new(a::OpenSettings),
        K::Home => Box::new(a::GoHome),
        K::Downloads => Box::new(a::OpenDownloads),
        K::SelectTab(_) => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_keystroke_of_a_command_with_an_action_is_bound() {
        let expected: usize = SHORTCUT_BINDINGS
            .iter()
            .filter(|(key, _)| action_for(*key).is_some())
            .map(|(_, strokes)| strokes.len())
            .sum();
        assert!(expected > 0);
        assert_eq!(bindings().len(), expected, "a keystroke failed to parse");
    }

    /// The engine takes these keys away from the page, so the app must be able to run them.
    #[test]
    fn everything_intercepted_in_a_page_has_an_action() {
        for (key, _) in SHORTCUT_BINDINGS {
            if key.intercept_in_page() {
                assert!(action_for(*key).is_some(), "{key:?} would be swallowed");
            }
        }
    }
}
