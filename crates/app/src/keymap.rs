//! Builds GPUI key bindings from `core`'s shortcut table, so the keymap and (from P3) the
//! engine's page-focused shortcut interception cannot drift apart.

use gpui::{App, KeyBinding};
use vbrowser_core::{ShortcutKey, SHORTCUT_BINDINGS};

use crate::actions as a;

pub fn bind(cx: &mut App) {
    cx.bind_keys(bindings());
}

/// One `KeyBinding` per (command, keystroke). Commands whose behavior lands in a later phase
/// (zoom, find, devtools, new window — P3) are in the table but not bound yet, so their keys
/// are not swallowed.
pub fn bindings() -> Vec<KeyBinding> {
    let mut out = Vec::new();
    for (key, strokes) in SHORTCUT_BINDINGS {
        for stroke in *strokes {
            if let Some(binding) = binding(*key, stroke) {
                out.push(binding);
            }
        }
    }
    out
}

fn binding(key: ShortcutKey, s: &str) -> Option<KeyBinding> {
    use ShortcutKey as K;
    Some(match key {
        K::NewTab => KeyBinding::new(s, a::NewTab, None),
        K::CloseTab => KeyBinding::new(s, a::CloseTab, None),
        K::ReopenTab => KeyBinding::new(s, a::ReopenTab, None),
        K::FocusOmnibox => KeyBinding::new(s, a::FocusOmnibox, None),
        K::NextTab => KeyBinding::new(s, a::NextTab, None),
        K::PrevTab => KeyBinding::new(s, a::PrevTab, None),
        K::LastTab => KeyBinding::new(s, a::LastTab, None),
        K::SelectTab(1) => KeyBinding::new(s, a::SelectTab1, None),
        K::SelectTab(2) => KeyBinding::new(s, a::SelectTab2, None),
        K::SelectTab(3) => KeyBinding::new(s, a::SelectTab3, None),
        K::SelectTab(4) => KeyBinding::new(s, a::SelectTab4, None),
        K::SelectTab(5) => KeyBinding::new(s, a::SelectTab5, None),
        K::SelectTab(6) => KeyBinding::new(s, a::SelectTab6, None),
        K::SelectTab(7) => KeyBinding::new(s, a::SelectTab7, None),
        K::SelectTab(8) => KeyBinding::new(s, a::SelectTab8, None),
        // P1 has no hard-reload distinction; both reload.
        K::Reload | K::HardReload => KeyBinding::new(s, a::Reload, None),
        K::Back => KeyBinding::new(s, a::GoBack, None),
        K::Forward => KeyBinding::new(s, a::GoForward, None),
        K::Fullscreen => KeyBinding::new(s, a::ToggleFullscreen, None),
        K::SelectTab(_)
        | K::ZoomIn
        | K::ZoomOut
        | K::ZoomReset
        | K::Find
        | K::DevTools
        | K::NewWindow => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `KeyBinding::new` panics on an unparsable keystroke, so building them all is the check.
    #[test]
    fn every_bound_keystroke_parses() {
        let all = bindings();
        // 19 commands bound with 1-3 strokes each; guard against the table silently emptying.
        assert!(all.len() >= 25, "only {} bindings", all.len());
    }
}
