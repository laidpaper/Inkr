//! A popup menu (spec §5 "Popups"). It fills its own borderless window (ADR-004) because it
//! overlaps the page. It closes when it loses activation, on Escape, and after a choice.

use std::rc::Rc;

use gpui::{
    div, prelude::*, px, size, App, Context, FocusHandle, IntoElement, KeyDownEvent, Pixels,
    Render, SharedString, Size, Subscription, Window,
};

use crate::theme::{self, metrics, type_scale, PaletteExt as _};

/// Vertical space a separator takes: a 1px line with 6px margins.
const SEPARATOR_HEIGHT: f32 = 13.0;
const BORDER: f32 = 1.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub label: SharedString,
    pub enabled: bool,
    /// Draw a line above this item.
    pub separator_before: bool,
}

/// Called in the menu's window, after it asked to close: the chosen item's index, or `None` for
/// Escape. (A click elsewhere just closes the menu.)
pub type Choose = Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>;

pub struct ContextMenu {
    items: Vec<MenuItem>,
    /// The row picked with the keyboard.
    selected: Option<usize>,
    choose: Choose,
    focus_handle: FocusHandle,
    _activation: Subscription,
}

/// The next enabled row from `from`, going down (`step` 1) or up (`step` -1), wrapping around.
fn next_enabled(items: &[MenuItem], from: Option<usize>, step: isize) -> Option<usize> {
    let len = items.len() as isize;
    if len == 0 {
        return None;
    }
    let start = from.map_or(if step > 0 { -1 } else { 0 }, |i| i as isize);
    (1..=len)
        .map(|n| (start + n * step).rem_euclid(len) as usize)
        .find(|&i| items[i].enabled)
}

impl ContextMenu {
    /// The window size that fits `items` exactly.
    pub fn window_size(items: &[MenuItem]) -> Size<Pixels> {
        let separators = items.iter().filter(|i| i.separator_before).count();
        let height = items.len() as f32 * metrics::MENU_ROW
            + separators as f32 * SEPARATOR_HEIGHT
            + 2. * (metrics::MENU_PADDING + BORDER);
        size(px(metrics::MENU_WIDTH), px(height))
    }

    pub fn new(
        items: Vec<MenuItem>,
        choose: Choose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        theme::apply(window, cx);
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle);
        // Clicking anywhere else deactivates the popup.
        let activation = cx.observe_window_activation(window, |_, window, _| {
            if !window.is_window_active() {
                window.remove_window();
            }
        });
        Self {
            items,
            selected: None,
            choose,
            focus_handle,
            _activation: activation,
        }
    }

    fn pick(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.items.get(index).is_some_and(|i| i.enabled) {
            let choose = self.choose.clone();
            window.remove_window();
            choose(Some(index), window, cx);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => {
                let choose = self.choose.clone();
                window.remove_window();
                choose(None, window, cx);
            }
            "down" => self.selected = next_enabled(&self.items, self.selected, 1),
            "up" => self.selected = next_enabled(&self.items, self.selected, -1),
            "enter" => {
                if let Some(index) = self.selected {
                    self.pick(index, window, cx);
                }
            }
            _ => return,
        }
        cx.notify();
    }
}

impl Render for ContextMenu {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        let mut menu = div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .flex()
            .flex_col()
            .p(px(metrics::MENU_PADDING))
            .bg(p.popover)
            .border_1()
            .border_color(p.border)
            .font_family(theme::SANS)
            .text_size(px(type_scale::UI_M));

        for (index, item) in self.items.iter().enumerate() {
            if item.separator_before {
                menu = menu.child(div().flex_none().my(px(6.)).h(px(1.)).bg(p.border));
            }
            let (hover, selected) = (p.hover, self.selected == Some(index));
            menu = menu.child(
                div()
                    .id(("menu-item", index))
                    .flex_none()
                    .h(px(metrics::MENU_ROW))
                    .px(px(10.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .text_color(if item.enabled { p.text } else { p.text_3 })
                    .when(selected, |d| d.bg(p.accent_soft))
                    .when(item.enabled, |d| {
                        d.cursor_pointer().hover(move |s| s.bg(hover)).on_click(
                            cx.listener(move |this, _, window, cx| this.pick(index, window, cx)),
                        )
                    })
                    .child(item.label.clone()),
            );
        }
        menu
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(enabled: &[bool]) -> Vec<MenuItem> {
        enabled
            .iter()
            .map(|&enabled| MenuItem {
                label: "x".into(),
                enabled,
                separator_before: false,
            })
            .collect()
    }

    #[test]
    fn keyboard_selection_skips_disabled_rows_and_wraps() {
        let rows = items(&[true, false, true]);
        assert_eq!(next_enabled(&rows, None, 1), Some(0));
        assert_eq!(next_enabled(&rows, Some(0), 1), Some(2));
        assert_eq!(next_enabled(&rows, Some(2), 1), Some(0));
        assert_eq!(next_enabled(&rows, None, -1), Some(2));
        assert_eq!(next_enabled(&rows, Some(0), -1), Some(2));
        assert_eq!(next_enabled(&items(&[false]), None, 1), None);
        assert_eq!(next_enabled(&[], None, 1), None);
    }

    #[test]
    fn the_window_fits_rows_and_separators() {
        let mut rows = items(&[true, true]);
        assert_eq!(f32::from(ContextMenu::window_size(&rows).height), 86.0);
        rows[1].separator_before = true;
        assert_eq!(f32::from(ContextMenu::window_size(&rows).height), 99.0);
    }
}
