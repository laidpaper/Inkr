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
    Print,
    ViewSource,
    History,
    Bookmark,
    ToggleBookmarksBar,
    BookmarkManager,
    Fullscreen,
    NewWindow,
    NewPrivateWindow,
    ClearData,
    Settings,
    Home,
    Downloads,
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
    (ShortcutKey::DevTools, &["f12", "ctrl-shift-i"]),
    (ShortcutKey::Print, &["ctrl-p"]),
    (ShortcutKey::ViewSource, &["ctrl-u"]),
    (ShortcutKey::History, &["ctrl-h"]),
    (ShortcutKey::Bookmark, &["ctrl-d"]),
    (ShortcutKey::ToggleBookmarksBar, &["ctrl-shift-b"]),
    (ShortcutKey::BookmarkManager, &["ctrl-shift-o"]),
    (ShortcutKey::Fullscreen, &["f11"]),
    (ShortcutKey::NewWindow, &["ctrl-n"]),
    (ShortcutKey::NewPrivateWindow, &["ctrl-shift-n"]),
    (ShortcutKey::ClearData, &["ctrl-shift-delete"]),
    (ShortcutKey::Settings, &["ctrl-,"]),
    (ShortcutKey::Home, &["alt-home"]),
    (ShortcutKey::Downloads, &["ctrl-j"]),
];

/// A key going down, as the engine sees it while the page has focus: a Windows virtual-key code
/// plus the modifiers held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPress {
    pub vk: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

/// The table's name for a virtual-key code (US layout for the punctuation keys).
fn key_name(vk: u32) -> Option<String> {
    Some(match vk {
        // '0'..'9' and 'A'..'Z' share their ASCII codes.
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk)?.to_ascii_lowercase().to_string(),
        // Numeric keypad digits.
        0x60..=0x69 => (vk - 0x60).to_string(),
        // F1..F12.
        0x70..=0x7B => format!("f{}", vk - 0x6F),
        0x09 => "tab".to_owned(),
        0x21 => "pageup".to_owned(),
        0x22 => "pagedown".to_owned(),
        0x25 => "left".to_owned(),
        0x27 => "right".to_owned(),
        0x24 => "home".to_owned(),
        0xBC => ",".to_owned(),
        0x2E => "delete".to_owned(),
        0x6B => "+".to_owned(),
        0x6D | 0xBD => "-".to_owned(),
        0xBB => "=".to_owned(),
        _ => return None,
    })
}

/// Splits `ctrl-shift-t` into its modifiers and key. The key itself may be `-` or `+`.
fn parse_stroke(stroke: &str) -> (bool, bool, bool, &str) {
    let (mut ctrl, mut shift, mut alt) = (false, false, false);
    let mut rest = stroke;
    loop {
        if let Some(r) = rest.strip_prefix("ctrl-") {
            (ctrl, rest) = (true, r);
        } else if let Some(r) = rest.strip_prefix("shift-") {
            (shift, rest) = (true, r);
        } else if let Some(r) = rest.strip_prefix("alt-") {
            (alt, rest) = (true, r);
        } else {
            return (ctrl, shift, alt, rest);
        }
    }
}

impl ShortcutKey {
    /// The command a keystroke of the table (`ctrl-shift-t`) is bound to.
    pub fn from_stroke(stroke: &str) -> Option<Self> {
        BINDINGS
            .iter()
            .find_map(|(key, strokes)| strokes.contains(&stroke).then_some(*key))
    }

    /// The command bound to this key press, if any. Modifiers must match exactly, so AltGr
    /// (Ctrl+Alt) typing never triggers a Ctrl shortcut.
    pub fn from_key_press(press: KeyPress) -> Option<Self> {
        let mut name = key_name(press.vk)?;
        let mut shift = press.shift;
        // On the main keyboard "+" is Shift+"=".
        if name == "=" && shift {
            name = "+".to_owned();
            shift = false;
        }
        BINDINGS.iter().find_map(|(key, strokes)| {
            strokes
                .iter()
                .any(|s| parse_stroke(s) == (press.ctrl, shift, press.alt, name.as_str()))
                .then_some(*key)
        })
    }

    /// Whether the engine takes this command away from a focused page and hands it to the app.
    ///
    /// Only commands the *app* must carry out. Reload, hard reload, back and forward are left to
    /// WebView2, which applies them to the focused page itself, as it does DevTools and printing.
    pub fn intercept_in_page(self) -> bool {
        use ShortcutKey as K;
        matches!(
            self,
            K::NewTab
                | K::CloseTab
                | K::ReopenTab
                | K::FocusOmnibox
                | K::NextTab
                | K::PrevTab
                | K::SelectTab(_)
                | K::LastTab
                | K::ZoomIn
                | K::ZoomOut
                | K::ZoomReset
                | K::Find
                | K::ViewSource
                | K::History
                | K::Bookmark
                | K::ToggleBookmarksBar
                | K::BookmarkManager
                | K::NewWindow
                | K::NewPrivateWindow
                | K::ClearData
                | K::Settings
                | K::Home
                | K::Downloads
                | K::Fullscreen
        )
    }

    /// Commands that must not repeat while the key is held (holding Ctrl+W must not close every
    /// tab).
    pub fn ignores_repeat(self) -> bool {
        use ShortcutKey as K;
        matches!(
            self,
            K::NewTab
                | K::CloseTab
                | K::ReopenTab
                | K::ViewSource
                | K::NewWindow
                | K::NewPrivateWindow
                | K::ClearData
                | K::Downloads
                | K::Fullscreen
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn press(vk: u32, mods: &str) -> KeyPress {
        KeyPress {
            vk,
            ctrl: mods.contains('c'),
            shift: mods.contains('s'),
            alt: mods.contains('a'),
        }
    }

    #[test]
    fn key_presses_match_the_table() {
        use ShortcutKey as K;
        let cases = [
            (0x54, "c", Some(K::NewTab)),       // Ctrl+T
            (0x54, "cs", Some(K::ReopenTab)),   // Ctrl+Shift+T
            (0x57, "c", Some(K::CloseTab)),     // Ctrl+W
            (0x4C, "c", Some(K::FocusOmnibox)), // Ctrl+L
            (0x44, "a", Some(K::FocusOmnibox)), // Alt+D
            (0x75, "", Some(K::FocusOmnibox)),  // F6
            (0x09, "c", Some(K::NextTab)),      // Ctrl+Tab
            (0x09, "cs", Some(K::PrevTab)),     // Ctrl+Shift+Tab
            (0x22, "c", Some(K::NextTab)),      // Ctrl+PgDn
            (0x21, "c", Some(K::PrevTab)),      // Ctrl+PgUp
            (0x31, "c", Some(K::SelectTab(1))), // Ctrl+1
            (0x68, "c", Some(K::SelectTab(8))), // Ctrl+Numpad8
            (0x39, "c", Some(K::LastTab)),      // Ctrl+9
            (0x74, "", Some(K::Reload)),        // F5
            (0x74, "c", Some(K::HardReload)),   // Ctrl+F5
            (0x25, "a", Some(K::Back)),         // Alt+Left
            (0xBB, "c", Some(K::ZoomIn)),       // Ctrl+=
            (0xBB, "cs", Some(K::ZoomIn)),      // Ctrl+Shift+= ("+")
            (0x6B, "c", Some(K::ZoomIn)),       // Ctrl+Numpad+
            (0xBD, "c", Some(K::ZoomOut)),      // Ctrl+-
            (0x30, "c", Some(K::ZoomReset)),    // Ctrl+0
            (0x7A, "", Some(K::Fullscreen)),    // F11
            (0xBC, "c", Some(K::Settings)),     // Ctrl+,
            (0x24, "a", Some(K::Home)),         // Alt+Home
            (0x24, "", None),                   // Home stays with the page
            (0x2E, "cs", Some(K::ClearData)),   // Ctrl+Shift+Delete
            (0x2E, "s", None),                  // Shift+Delete stays with the page
            // Not shortcuts: plain typing, missing or extra modifiers, AltGr, unknown keys.
            (0x54, "", None),
            (0x54, "s", None),
            (0x54, "ca", None),
            (0x57, "cs", None),
            (0x09, "", None),
            (0x43, "c", None), // Ctrl+C stays with the page
            (0x56, "c", None), // Ctrl+V stays with the page
            (0x0D, "c", None),
        ];
        for (vk, mods, expected) in cases {
            assert_eq!(
                ShortcutKey::from_key_press(press(vk, mods)),
                expected,
                "vk={vk:#x} mods={mods:?}"
            );
        }
    }

    #[test]
    fn strokes_look_up_their_command() {
        assert_eq!(
            ShortcutKey::from_stroke("ctrl-shift-t"),
            Some(ShortcutKey::ReopenTab)
        );
        assert_eq!(
            ShortcutKey::from_stroke("alt-d"),
            Some(ShortcutKey::FocusOmnibox)
        );
        assert_eq!(ShortcutKey::from_stroke("ctrl-c"), None);
    }

    #[test]
    fn every_table_keystroke_is_reachable_from_a_key_press() {
        // Guards against a binding whose key name the virtual-key mapping cannot produce.
        let all: Vec<(u32, bool)> = (0u32..=0xFF)
            .flat_map(|vk| [(vk, false), (vk, true)])
            .collect();
        for (key, strokes) in BINDINGS {
            for stroke in *strokes {
                let (ctrl, _, alt, _) = parse_stroke(stroke);
                let found = all.iter().any(|&(vk, shift)| {
                    ShortcutKey::from_key_press(KeyPress {
                        vk,
                        ctrl,
                        shift,
                        alt,
                    }) == Some(*key)
                });
                assert!(found, "{stroke} cannot be produced");
            }
        }
    }

    #[test]
    fn the_page_keeps_what_the_app_does_not_handle() {
        use ShortcutKey as K;
        for key in [
            K::NewTab,
            K::CloseTab,
            K::NextTab,
            K::FocusOmnibox,
            K::SelectTab(3),
        ] {
            assert!(key.intercept_in_page(), "{key:?}");
        }
        for key in [K::Reload, K::HardReload, K::Back, K::DevTools, K::Print] {
            assert!(!key.intercept_in_page(), "{key:?}");
        }
        assert!(K::CloseTab.ignores_repeat() && !K::NextTab.ignores_repeat());
    }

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
