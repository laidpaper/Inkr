//! The right-click menu of a text field that sits next to a page. gpui-component draws its own
//! inside the window, where the page covers it (ADR-004), so these fields report the click instead
//! and the host shows this menu in a window of its own.

use gpui::{Action, Context, Entity, EntityInputHandler as _, Focusable as _, Window};
use gpui_component::input::{Copy, Cut, InputState, Paste, SelectAll};

use crate::context_menu::MenuItem;

/// Whether any text of `input` is selected.
pub(crate) fn has_selection<T>(
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<T>,
) -> bool {
    input.update(cx, |input, cx| {
        input
            .selected_text_range(false, window, cx)
            .is_some_and(|selection| !selection.range.is_empty())
    })
}

/// The menu's rows, in the order [`run`] numbers them.
pub(crate) fn items<T>(selected: bool, cx: &mut Context<T>) -> Vec<MenuItem> {
    let can_paste = cx.read_from_clipboard().is_some();
    [
        ("Cut", selected, false),
        ("Copy", selected, false),
        ("Paste", can_paste, false),
        ("Select all", true, true),
    ]
    .into_iter()
    .map(|(label, enabled, separator_before)| MenuItem {
        label: label.into(),
        enabled,
        separator_before,
    })
    .collect()
}

/// Carries out row `index` in `input`.
pub(crate) fn run<T>(
    input: &Entity<InputState>,
    index: usize,
    window: &mut Window,
    cx: &mut Context<T>,
) {
    let action: Box<dyn Action> = match index {
        0 => Box::new(Cut),
        1 => Box::new(Copy),
        2 => Box::new(Paste),
        3 => Box::new(SelectAll),
        _ => return,
    };
    // Actions go to whatever has the keyboard.
    let focus = input.read(cx).focus_handle(cx);
    window.focus(&focus);
    window.dispatch_action(action, cx);
}
