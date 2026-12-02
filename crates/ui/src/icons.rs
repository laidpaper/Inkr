//! Lucide icons (stroke 1.6, see `assets/icons/LICENSE`) and the `AssetSource` that serves them.

use std::borrow::Cow;

use gpui::{px, svg, AssetSource, Hsla, Result, SharedString, Styled as _, Svg};
use gpui_component::IconNamed;

/// The icons this app uses. File names are `assets/icons/<kebab-case>.svg`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    ArrowLeft,
    ArrowRight,
    RotateCw,
    X,
    Plus,
    Ellipsis,
    Lock,
    Info,
    LoaderCircle,
    CircleAlert,
    CircleX,
    Search,
    Globe,
    Star,
    StarFilled,
    Folder,
    Pencil,
    ChevronUp,
    ChevronDown,
    Volume2,
    VolumeX,
    Shield,
    ShieldOff,
}

impl IconNamed for Icon {
    fn path(self) -> SharedString {
        match self {
            Icon::ArrowLeft => "icons/arrow-left.svg",
            Icon::ArrowRight => "icons/arrow-right.svg",
            Icon::RotateCw => "icons/rotate-cw.svg",
            Icon::X => "icons/x.svg",
            Icon::Plus => "icons/plus.svg",
            Icon::Ellipsis => "icons/ellipsis.svg",
            Icon::Lock => "icons/lock.svg",
            Icon::Info => "icons/info.svg",
            Icon::LoaderCircle => "icons/loader-circle.svg",
            Icon::CircleAlert => "icons/circle-alert.svg",
            Icon::CircleX => "icons/circle-x.svg",
            Icon::Search => "icons/search.svg",
            Icon::Globe => "icons/globe.svg",
            Icon::Star => "icons/star.svg",
            Icon::StarFilled => "icons/star-filled.svg",
            Icon::Folder => "icons/folder.svg",
            Icon::Pencil => "icons/pencil.svg",
            Icon::ChevronUp => "icons/chevron-up.svg",
            Icon::ChevronDown => "icons/chevron-down.svg",
            Icon::Volume2 => "icons/volume-2.svg",
            Icon::VolumeX => "icons/volume-x.svg",
            Icon::Shield => "icons/shield.svg",
            Icon::ShieldOff => "icons/shield-off.svg",
        }
        .into()
    }
}

impl Icon {
    /// A square monochrome icon of `size` logical px tinted `color`.
    pub fn svg(self, size: f32, color: Hsla) -> Svg {
        svg()
            .path(self.path())
            .size(px(size))
            .flex_none()
            .text_color(color)
    }
}

macro_rules! icon {
    ($name:literal) => {
        Some(Cow::Borrowed(
            &include_bytes!(concat!("../../../assets/icons/", $name, ".svg"))[..],
        ))
    };
}

/// Serves `icons/*.svg`, including the aliases gpui-component's own widgets ask for
/// (`close`, `loader`, `circle-x`).
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(match path {
            "icons/arrow-left.svg" => icon!("arrow-left"),
            "icons/arrow-right.svg" => icon!("arrow-right"),
            "icons/rotate-cw.svg" => icon!("rotate-cw"),
            "icons/x.svg" | "icons/close.svg" => icon!("x"),
            "icons/plus.svg" => icon!("plus"),
            "icons/ellipsis.svg" => icon!("ellipsis"),
            "icons/lock.svg" => icon!("lock"),
            "icons/info.svg" => icon!("info"),
            "icons/loader-circle.svg" | "icons/loader.svg" => icon!("loader-circle"),
            "icons/circle-alert.svg" => icon!("circle-alert"),
            "icons/circle-x.svg" => icon!("circle-x"),
            "icons/search.svg" => icon!("search"),
            "icons/globe.svg" => icon!("globe"),
            "icons/star.svg" => icon!("star"),
            "icons/star-filled.svg" => icon!("star-filled"),
            "icons/folder.svg" => icon!("folder"),
            "icons/pencil.svg" => icon!("pencil"),
            "icons/chevron-up.svg" => icon!("chevron-up"),
            "icons/chevron-down.svg" => icon!("chevron-down"),
            "icons/volume-2.svg" => icon!("volume-2"),
            "icons/volume-x.svg" => icon!("volume-x"),
            "icons/shield.svg" => icon!("shield"),
            "icons/shield-off.svg" => icon!("shield-off"),
            _ => None,
        })
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &[Icon] = &[
        Icon::ArrowLeft,
        Icon::ArrowRight,
        Icon::RotateCw,
        Icon::X,
        Icon::Plus,
        Icon::Ellipsis,
        Icon::Lock,
        Icon::Info,
        Icon::LoaderCircle,
        Icon::CircleAlert,
        Icon::CircleX,
        Icon::Search,
        Icon::Globe,
        Icon::Star,
        Icon::StarFilled,
        Icon::Folder,
        Icon::Pencil,
        Icon::ChevronUp,
        Icon::ChevronDown,
        Icon::Volume2,
        Icon::VolumeX,
        Icon::Shield,
        Icon::ShieldOff,
    ];

    #[test]
    fn every_icon_path_is_served_and_is_svg() {
        for icon in ALL {
            let path = icon.path();
            let bytes = Assets.load(&path).expect("load").unwrap_or_default();
            let text = std::str::from_utf8(&bytes).expect("utf8");
            assert!(text.starts_with("<svg"), "{path} is not an svg");
            assert!(text.contains("stroke-width=\"1.6\""), "{path} stroke width");
        }
    }

    #[test]
    fn gpui_component_aliases_are_served() {
        for alias in ["icons/close.svg", "icons/loader.svg", "icons/circle-x.svg"] {
            assert!(Assets.load(alias).expect("load").is_some(), "{alias}");
        }
        assert!(Assets.load("icons/nope.svg").expect("load").is_none());
    }
}
