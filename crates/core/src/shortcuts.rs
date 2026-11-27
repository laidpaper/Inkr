//! The single shortcut table. The GPUI keymap (app) and, from P3, the engine's
//! `AcceleratorKeyPressed` interception are both built from it so they cannot drift apart.

/// A browser command reachable by keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortcutKey {
    NewTab,
    CloseTab,
    ReopenTab,
    FocusOmnibox,
    NextTab,
    PrevTab,
    /// Select tab `1..=8` (Ctrl+1..8).
    SelectTab(u8),
    /// Ctrl+9: the last tab.
    LastTab,
    Reload,
    HardReload,
    Back,
    Forward,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Find,
    DevTools,
    Fullscreen,
    NewWindow,
}

/// Keystrokes in GPUI's format (`ctrl-shift-t`, `alt-left`, `f6`, …), lower-case.
pub const BINDINGS: &[(ShortcutKey, &[&str])] = &[
    (ShortcutKey::NewTab, &["ctrl-t"]),
    (ShortcutKey::CloseTab, &["ctrl-w"]),
    (ShortcutKey::ReopenTab, &["ctrl-shift-t"]),
    (ShortcutKey::FocusOmnibox, &["ctrl-l", "alt-d", "f6"]),
    (ShortcutKey::NextTab, &["ctrl-tab", "ctrl-pagedown"]),
    (ShortcutKey::PrevTab, &["ctrl-shift-tab", "ctrl-pageup"]),
    (ShortcutKey::SelectTab(1), &["ctrl-1"]),
    (ShortcutKey::SelectTab(2), &["ctrl-2"]),
    (ShortcutKey::SelectTab(3), &["ctrl-3"]),
    (ShortcutKey::SelectTab(4), &["ctrl-4"]),
    (ShortcutKey::SelectTab(5), &["ctrl-5"]),
    (ShortcutKey::SelectTab(6), &["ctrl-6"]),
    (ShortcutKey::SelectTab(7), &["ctrl-7"]),
    (ShortcutKey::SelectTab(8), &["ctrl-8"]),
    (ShortcutKey::LastTab, &["ctrl-9"]),
    (ShortcutKey::Reload, &["f5", "ctrl-r"]),
    (ShortcutKey::HardReload, &["ctrl-f5", "ctrl-shift-r"]),
    (ShortcutKey::Back, &["alt-left"]),
    (ShortcutKey::Forward, &["alt-right"]),
    (ShortcutKey::ZoomIn, &["ctrl-=", "ctrl-+"]),
    (ShortcutKey::ZoomOut, &["ctrl--"]),
    (ShortcutKey::ZoomReset, &["ctrl-0"]),
    (ShortcutKey::Find, &["ctrl-f"]),
    (ShortcutKey::DevTools, &["f12"]),
    (ShortcutKey::Fullscreen, &["f11"]),
    (ShortcutKey::NewWindow, &["ctrl-n"]),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn no_keystroke_is_bound_twice() {
        let mut seen = HashSet::new();
        for (key, strokes) in BINDINGS {
            for s in *strokes {
                assert!(
                    seen.insert(*s),
                    "{s} bound more than once (second: {key:?})"
                );
            }
        }
    }

    #[test]
    fn every_command_appears_once_and_has_keys() {
        let mut seen = HashSet::new();
        for (key, strokes) in BINDINGS {
            assert!(!strokes.is_empty(), "{key:?} has no keystrokes");
            assert!(seen.insert(*key), "{key:?} listed twice");
        }
        for n in 1..=8 {
            assert!(seen.contains(&ShortcutKey::SelectTab(n)), "SelectTab({n})");
        }
    }

    #[test]
    fn keystrokes_are_lowercase_and_non_empty() {
        for (_, strokes) in BINDINGS {
            for s in *strokes {
                assert!(!s.is_empty() && *s == s.to_ascii_lowercase(), "{s}");
            }
        }
    }
}
