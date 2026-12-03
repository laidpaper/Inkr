//! "Paper & Ink" design tokens (plan/design/design-spec.md) and how they are applied to
//! gpui-component's theme. This is the only file with color literals.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use gpui::{px, rgb, rgba, App, Global, Hsla, Window, WindowAppearance};
use gpui_component::Theme;
use inkr_core::{ThemeChoice, PROFILE_COLORS};

/// Font families (bundled, see `fonts.rs`). If loading ever fails, GPUI falls back to a system
/// font; the spec's fallbacks are Segoe UI (sans) and Georgia (serif).
pub const SANS: &str = "Inter";
pub const SERIF: &str = "Newsreader";

/// Layout metrics, logical px (spec §4).
pub mod metrics {
    pub const TAB_STRIP_HEIGHT: f32 = 44.0;
    pub const TAB_HEIGHT: f32 = 36.0;
    pub const TAB_MIN_WIDTH: f32 = 72.0;
    pub const TAB_MAX_WIDTH: f32 = 232.0;
    pub const TAB_PINNED_WIDTH: f32 = 44.0;
    /// Strip space kept free of tabs, so the window can always be dragged.
    pub const DRAG_RESERVE: f32 = 40.0;
    pub const MENU_WIDTH: f32 = 220.0;
    pub const MENU_ROW: f32 = 36.0;
    pub const MENU_PADDING: f32 = 6.0;
    pub const TOOLBAR_HEIGHT: f32 = 52.0;
    pub const TOOLBAR_PADDING_X: f32 = 10.0;
    pub const TOOLBAR_GAP: f32 = 4.0;
    pub const TOOLBAR_BUTTON: f32 = 34.0;
    pub const OMNIBOX_HEIGHT: f32 = 38.0;
    pub const NEW_TAB_BUTTON: f32 = 30.0;
    /// Bars below the toolbar (find, permission, download).
    pub const BAR_HEIGHT: f32 = 44.0;
    pub const BOOKMARKS_BAR_HEIGHT: f32 = 36.0;
    pub const TAB_CLOSE_BUTTON: f32 = 22.0;

    pub const RADIUS_SM: f32 = 6.0;
    pub const RADIUS_MD: f32 = 9.0;
    pub const RADIUS_LG: f32 = 12.0;

    pub const ICON_TAB_CLOSE: f32 = 14.0;
    pub const ICON_OMNIBOX: f32 = 16.0;
    pub const ICON_TOOLBAR: f32 = 18.0;
}

/// Type scale (spec §3): sizes and line heights in px.
pub mod type_scale {
    pub const UI_L: f32 = 15.0;
    pub const UI_M: f32 = 14.0;
    pub const UI_S: f32 = 12.5;
    pub const TITLE: f32 = 28.0;
    pub const BODY_SERIF: f32 = 18.0;
}

/// Color tokens (spec §2).
#[derive(Debug, Clone)]
pub struct Palette {
    pub dark: bool,
    /// Tab strip background, title bar.
    pub chrome: Hsla,
    /// Toolbar, active tab, internal pages' background.
    pub raised: Hsla,
    /// Omnibox and inputs (rest).
    pub field: Hsla,
    /// Omnibox and inputs (focused).
    pub field_focus: Hsla,
    pub popover: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub text: Hsla,
    pub text_2: Hsla,
    pub text_3: Hsla,
    pub hover: Hsla,
    pub press: Hsla,
    pub accent: Hsla,
    pub accent_soft: Hsla,
    pub on_accent: Hsla,
    pub danger: Hsla,
    pub shadow: Hsla,
    /// Window-control circles (macOS/Linux style): close, minimize, maximize.
    pub control_close: Hsla,
    pub control_minimize: Hsla,
    pub control_maximize: Hsla,
}

impl Palette {
    /// Light theme.
    pub fn paper() -> Self {
        Self {
            dark: false,
            chrome: rgb(0xEFEAE0).into(),
            raised: rgb(0xF7F4ED).into(),
            field: rgb(0xFFFDF9).into(),
            field_focus: rgb(0xFFFFFF).into(),
            popover: rgb(0xFFFDF9).into(),
            border: rgb(0xE2DCCF).into(),
            border_strong: rgb(0xCFC7B6).into(),
            text: rgb(0x1F1D1A).into(),
            text_2: rgb(0x5F584C).into(),
            text_3: rgb(0x948B7B).into(),
            hover: rgba(0x1F1D1A0F).into(), // 6%
            press: rgba(0x1F1D1A1A).into(), // 10%
            accent: rgb(0x1F6B4A).into(),
            accent_soft: rgba(0x1F6B4A24).into(), // 14%
            on_accent: rgb(0xFFFDF9).into(),
            danger: rgb(0xB4432F).into(),
            shadow: rgba(0x3C301C1F).into(), // .12
            control_close: rgb(0xFF5F57).into(),
            control_minimize: rgb(0xFEBC2E).into(),
            control_maximize: rgb(0x28C840).into(),
        }
    }

    /// Dark theme.
    pub fn ink() -> Self {
        Self {
            dark: true,
            chrome: rgb(0x161513).into(),
            raised: rgb(0x1E1D1A).into(),
            field: rgb(0x282622).into(),
            field_focus: rgb(0x2E2C27).into(),
            popover: rgb(0x262420).into(),
            border: rgb(0x34312B).into(),
            border_strong: rgb(0x48443C).into(),
            text: rgb(0xEDE6D6).into(),
            text_2: rgb(0xB8AF9D).into(),
            text_3: rgb(0x857D6E).into(),
            hover: rgba(0xEDE6D612).into(), // 7%
            press: rgba(0xEDE6D61F).into(), // 12%
            accent: rgb(0x7CC59C).into(),
            accent_soft: rgba(0x7CC59C29).into(), // 16%
            on_accent: rgb(0x14130F).into(),
            danger: rgb(0xE58A73).into(),
            shadow: rgba(0x00000073).into(), // .45
            control_close: rgb(0xFF5F57).into(),
            control_minimize: rgb(0xFEBC2E).into(),
            control_maximize: rgb(0x28C840).into(),
        }
    }

    /// Private browsing: Ink with a violet cast, so it cannot be mistaken for a normal window.
    pub fn private() -> Self {
        Self {
            chrome: rgb(0x1E1729).into(),
            raised: rgb(0x28203A).into(),
            field: rgb(0x322946).into(),
            field_focus: rgb(0x392F50).into(),
            popover: rgb(0x2F2742).into(),
            border: rgb(0x453A5C).into(),
            border_strong: rgb(0x5C4F78).into(),
            accent: rgb(0xC4A7F5).into(),
            accent_soft: rgba(0xC4A7F529).into(), // 16%
            on_accent: rgb(0x1A1424).into(),
            ..Self::ink()
        }
    }

    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::ink(),
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::paper(),
        }
    }
}

/// The color that marks a profile (`inkr_core::PROFILE_COLORS` of them).
pub fn profile_color(index: u8) -> Hsla {
    const COLORS: [u32; PROFILE_COLORS as usize] =
        [0x1F6B4A, 0x2F6FB3, 0xB4572F, 0x8A4FB0, 0xA67C12, 0xB43F6B];
    rgb(COLORS[usize::from(index % PROFILE_COLORS)]).into()
}

/// Set once at startup by a private run.
static PRIVATE: AtomicBool = AtomicBool::new(false);

/// Makes this process use the private-browsing palette. Call before [`init`].
pub fn use_private_palette() {
    PRIVATE.store(true, Ordering::Relaxed);
}

fn is_private() -> bool {
    PRIVATE.load(Ordering::Relaxed)
}

fn palette_for(appearance: WindowAppearance) -> Palette {
    if is_private() {
        Palette::private()
    } else {
        Palette::for_appearance(appearance)
    }
}

/// The theme the settings ask for: 0 as the system, 1 light, 2 dark.
static CHOICE: AtomicU8 = AtomicU8::new(0);

/// Sets the theme the user chose. Takes effect at the next [`apply`].
pub fn set_choice(choice: ThemeChoice) {
    let code = match choice {
        ThemeChoice::System => 0,
        ThemeChoice::Light => 1,
        ThemeChoice::Dark => 2,
    };
    CHOICE.store(code, Ordering::Relaxed);
}

fn chosen_appearance() -> Option<WindowAppearance> {
    match CHOICE.load(Ordering::Relaxed) {
        1 => Some(WindowAppearance::Light),
        2 => Some(WindowAppearance::Dark),
        _ => None,
    }
}

/// `Hsla` with lightness shifted by `delta` (used for accent hover/pressed).
fn shift_lightness(color: Hsla, delta: f32) -> Hsla {
    Hsla {
        l: (color.l + delta).clamp(0.0, 1.0),
        ..color
    }
}

struct ActivePalette(Palette);

impl Global for ActivePalette {}

/// Read the active palette: `cx.palette()`.
pub trait PaletteExt {
    fn palette(&self) -> &Palette;
}

impl PaletteExt for App {
    fn palette(&self) -> &Palette {
        &self.global::<ActivePalette>().0
    }
}

/// Developer override: `INKR_THEME=dark|light` ignores the Windows setting (for screenshots
/// and checking both themes without changing the system theme).
fn forced_appearance() -> Option<WindowAppearance> {
    if is_private() {
        return Some(WindowAppearance::Dark);
    }
    developer_appearance().or_else(chosen_appearance)
}

fn developer_appearance() -> Option<WindowAppearance> {
    match std::env::var("INKR_THEME")
        .ok()?
        .to_ascii_lowercase()
        .as_str()
    {
        "dark" | "ink" => Some(WindowAppearance::Dark),
        "light" | "paper" => Some(WindowAppearance::Light),
        _ => None,
    }
}

/// Installs the palette global before any window exists, so `cx.palette()` never panics.
/// Call right after `gpui_component::init`.
pub fn init(cx: &mut App) {
    let appearance = forced_appearance().unwrap_or_else(|| cx.window_appearance());
    let palette = palette_for(appearance);
    cx.set_global(ActivePalette(palette));
}

/// Picks Paper or Ink from the window's appearance, then makes gpui-component's theme match
/// (spec §8 mapping). Call at startup and whenever the window appearance changes, because
/// `Theme::sync_system_appearance` resets the colors it maps.
pub fn apply(window: &mut Window, cx: &mut App) {
    let appearance = forced_appearance().unwrap_or_else(|| window.appearance());
    let palette = palette_for(appearance);
    Theme::change(appearance, Some(window), cx);

    let theme = Theme::global_mut(cx);
    theme.font_family = SANS.into();
    theme.font_size = px(type_scale::UI_M);
    theme.radius = px(metrics::RADIUS_MD);
    theme.radius_lg = px(metrics::RADIUS_LG);

    let c = &mut theme.colors;
    c.background = palette.raised;
    c.foreground = palette.text;
    c.border = palette.border;
    c.input = palette.border;
    c.muted = palette.chrome;
    c.muted_foreground = palette.text_2;
    c.accent = palette.hover;
    c.accent_foreground = palette.text;
    c.primary = palette.accent;
    c.primary_hover = shift_lightness(palette.accent, 0.08);
    c.primary_active = shift_lightness(palette.accent, -0.08);
    c.primary_foreground = palette.on_accent;
    c.ring = palette.accent;
    c.caret = palette.accent;
    c.link = palette.accent;
    c.progress_bar = palette.accent;
    c.selection = palette.accent_soft;
    c.list_active = palette.accent_soft;
    c.popover = palette.popover;
    c.popover_foreground = palette.text;
    c.list_hover = palette.hover;
    c.tab_bar = palette.chrome;
    c.title_bar = palette.chrome;
    c.tab = palette.chrome;
    c.tab_foreground = palette.text_2;
    c.tab_active = palette.raised;
    c.tab_active_foreground = palette.text;
    c.danger = palette.danger;
    c.scrollbar_thumb = palette.border_strong;

    cx.set_global(ActivePalette(palette));
    window.refresh();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_and_ink_differ_and_flag_dark() {
        let (paper, ink) = (Palette::paper(), Palette::ink());
        assert!(!paper.dark && ink.dark);
        assert_ne!(paper.chrome, ink.chrome);
        // Text must be lighter than the background in Ink, darker in Paper.
        assert!(ink.text.l > ink.raised.l);
        assert!(paper.text.l < paper.raised.l);
    }

    #[test]
    fn the_private_palette_is_dark_and_its_own() {
        let private = Palette::private();
        assert!(private.dark);
        assert_ne!(private.chrome, Palette::ink().chrome);
        assert_ne!(profile_color(0), profile_color(1));
        assert_eq!(profile_color(PROFILE_COLORS), profile_color(0));
    }

    #[test]
    fn appearance_mapping() {
        assert!(Palette::for_appearance(WindowAppearance::Dark).dark);
        assert!(Palette::for_appearance(WindowAppearance::VibrantDark).dark);
        assert!(!Palette::for_appearance(WindowAppearance::Light).dark);
    }

    #[test]
    fn lightness_shift_clamps() {
        let c = rgb(0xFFFFFF).into();
        assert!(shift_lightness(c, 0.5).l <= 1.0);
        assert!(shift_lightness(c, -2.0).l >= 0.0);
    }
}
