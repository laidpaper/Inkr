//! The toolbar (spec §5 "Toolbar buttons"): Back, Forward, Reload/Stop, omnibox, Menu.

use gpui::{
    div, prelude::*, px, AnyElement, App, Entity, IntoElement, RenderOnce, SharedString, Window,
};

use crate::{
    icons::Icon,
    omnibox::Omnibox,
    tab_strip::Callback,
    theme::{self, metrics, type_scale, Palette, PaletteExt as _},
};

/// Says whose window this is, when that is not obvious.
#[derive(Debug, Clone)]
pub struct ProfileChip {
    pub label: SharedString,
    /// Index into the profile colors.
    pub color: u8,
}

#[derive(IntoElement)]
pub struct Toolbar {
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub loading: bool,
    pub omnibox: Entity<Omnibox>,
    pub profile: Option<ProfileChip>,
    pub on_back: Callback,
    pub on_forward: Callback,
    pub on_reload: Callback,
    pub on_stop: Callback,
    pub on_menu: Callback,
}

impl RenderOnce for Toolbar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette().clone();

        // Reload and Stop swap instantly with the loading state.
        let (reload_icon, reload_cb) = if self.loading {
            (Icon::X, self.on_stop)
        } else {
            (Icon::RotateCw, self.on_reload)
        };

        div()
            .id("toolbar")
            .flex_none()
            .w_full()
            .h(px(metrics::TOOLBAR_HEIGHT))
            .px(px(metrics::TOOLBAR_PADDING_X))
            .gap(px(metrics::TOOLBAR_GAP))
            .flex()
            .flex_row()
            .items_center()
            .bg(p.raised)
            .border_b_1()
            .border_color(p.border)
            .child(button(
                "toolbar-back",
                Icon::ArrowLeft,
                self.can_go_back,
                &p,
                self.on_back,
            ))
            .child(button(
                "toolbar-forward",
                Icon::ArrowRight,
                self.can_go_forward,
                &p,
                self.on_forward,
            ))
            .child(button("toolbar-reload", reload_icon, true, &p, reload_cb))
            .child(self.omnibox)
            .children(
                self.profile
                    .map(|chip| profile_chip(chip, &p, self.on_menu.clone())),
            )
            .child(button(
                "toolbar-menu",
                Icon::Ellipsis,
                true,
                &p,
                self.on_menu,
            ))
    }
}

fn profile_chip(chip: ProfileChip, p: &Palette, on_click: Callback) -> AnyElement {
    let hover = p.press;
    div()
        .id("toolbar-profile")
        .flex_none()
        .h(px(26.))
        .max_w(px(180.))
        .px(px(10.))
        .rounded(px(13.))
        .bg(p.hover)
        .flex()
        .items_center()
        .gap(px(6.))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .on_click(move |_, window, cx| on_click(window, cx))
        .text_size(px(type_scale::UI_S))
        .text_color(p.text_2)
        .child(
            div()
                .flex_none()
                .size(px(9.))
                .rounded(px(4.5))
                .bg(theme::profile_color(chip.color)),
        )
        .child(div().truncate().child(chip.label))
        .into_any_element()
}

/// A 34×34 ghost button. Disabled buttons are dimmed and inert.
fn button(
    id: &'static str,
    icon: Icon,
    enabled: bool,
    p: &Palette,
    on_click: Callback,
) -> AnyElement {
    let icon_color = if enabled {
        p.text_2
    } else {
        p.text_3.opacity(0.55)
    };
    let (hover, press) = (p.hover, p.press);

    let hover_icon = p.text;
    let mut symbol = icon.svg(metrics::ICON_TOOLBAR, icon_color);
    if enabled {
        // The icon darkens with its button's hover (spec §5).
        symbol = symbol.group_hover(id, move |s| s.text_color(hover_icon));
    }

    div()
        .id(id)
        .group(id)
        .flex_none()
        .size(px(metrics::TOOLBAR_BUTTON))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(metrics::RADIUS_MD))
        .when(enabled, move |d| {
            d.cursor_pointer()
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(press))
                .on_click(move |_, window, cx| on_click(window, cx))
        })
        .child(symbol)
        .into_any_element()
}
