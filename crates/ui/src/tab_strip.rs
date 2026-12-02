//! The tab strip (spec §5 "Tab"). Pure view: takes tab data and callbacks, no engine knowledge.

use std::{rc::Rc, sync::Arc, time::Duration};

use gpui::{
    div, percentage, prelude::*, px, Animation, AnimationExt as _, AnyElement, App, Context,
    DragMoveEvent, Empty, FontWeight, IntoElement, MouseButton, MouseDownEvent, Pixels, Point,
    RenderOnce, ScrollHandle, SharedString, Transformation, Window, WindowControlArea,
};
use vbrowser_core::TabId;

use crate::{
    icons::Icon,
    theme::{metrics, type_scale, Palette, PaletteExt as _},
    window_controls::{Side, WindowControls, SIDE},
};

/// Height in logical px of the top band reserved for resizing the window (GPUI's own top resize
/// band is the system frame height, 4px at 100% scale).
const RESIZE_BAND: f32 = 4.0;

/// What the strip needs to draw one tab.
#[derive(Debug, Clone)]
pub struct TabItem {
    pub id: TabId,
    pub title: SharedString,
    pub active: bool,
    pub loading: bool,
    pub crashed: bool,
    /// Pinned tabs are icon-only and come first.
    pub pinned: bool,
    pub audible: bool,
    pub muted: bool,
    /// The page is suspended or gone (the tab lingers); its icon is shown dimmed.
    pub dimmed: bool,
    /// Decoded favicon, if the page has one.
    pub favicon: Option<Arc<gpui::Image>>,
}

pub type TabCallback = Rc<dyn Fn(TabId, &mut Window, &mut App)>;
pub type Callback = Rc<dyn Fn(&mut Window, &mut App)>;
/// A tab and its new position.
pub type MoveCallback = Rc<dyn Fn(TabId, usize, &mut Window, &mut App)>;
/// A tab and whether the pointer is now over it.
pub type HoverCallback = Rc<dyn Fn(TabId, bool, &mut Window, &mut App)>;
/// A tab and where it was right-clicked.
pub type MenuCallback = Rc<dyn Fn(TabId, Point<Pixels>, &mut Window, &mut App)>;

/// What the strip reports back.
#[derive(Clone)]
pub struct TabStripCallbacks {
    pub activate: TabCallback,
    pub close: TabCallback,
    pub new_tab: Callback,
    /// A dragged tab is over the tab at this position and wants to be there.
    pub move_to: MoveCallback,
    /// The pointer entered (`Some`) or left a tab.
    pub hover: HoverCallback,
    /// Right click, at this window position.
    pub menu: MenuCallback,
    pub toggle_mute: TabCallback,
}

/// The value carried while a tab is dragged. Nothing is drawn under the pointer: the tab itself
/// moves along the strip.
#[derive(Debug, Clone, Copy)]
struct DraggedTab(TabId);

#[derive(IntoElement)]
pub struct TabStrip {
    tabs: Vec<TabItem>,
    hovered: Option<TabId>,
    /// Scroll position of the tabs, owned by the window so it survives redraws.
    scroll: ScrollHandle,
    callbacks: TabStripCallbacks,
}

impl TabStrip {
    pub fn new(
        tabs: Vec<TabItem>,
        hovered: Option<TabId>,
        scroll: ScrollHandle,
        callbacks: TabStripCallbacks,
    ) -> Self {
        Self {
            tabs,
            hovered,
            scroll,
            callbacks,
        }
    }
}

impl RenderOnce for TabStrip {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette().clone();
        let quiet = |tab: &TabItem| !tab.active && self.hovered != Some(tab.id);

        // One child per tab, so that scrolling to a tab is scrolling to its child.
        let children: Vec<AnyElement> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| {
                // A hairline between two neighbours that are neither active nor hovered.
                let separator = quiet(tab) && self.tabs.get(index + 1).is_some_and(quiet);
                tab_element(tab, index, separator, &p, &self.callbacks).into_any_element()
            })
            .collect();

        let on_new = self.callbacks.new_tab.clone();
        let new_tab = div()
            .id("new-tab")
            .flex_none()
            .ml(px(6.))
            .mb(px((metrics::TAB_HEIGHT - metrics::NEW_TAB_BUTTON) / 2.))
            .size(px(metrics::NEW_TAB_BUTTON))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(metrics::RADIUS_MD))
            .cursor_pointer()
            // Blocks the drag region beneath, so clicks reach the button (ADR-005).
            .occlude()
            .hover(|s| s.bg(p.hover))
            .active(|s| s.bg(p.press))
            .on_click(move |_, window, cx| on_new(window, cx))
            .child(Icon::Plus.svg(metrics::ICON_OMNIBOX, p.text_2));

        // The strip is the window's title bar (ADR-005). The drag region and the window controls
        // are siblings: GPUI answers `WM_NCHITTEST` with the first matching area, so controls
        // nested inside the drag region would never be hit.
        let drag = div()
            .id("tab-strip-drag")
            // `occlude`: see the note in `window_controls.rs`; without it the focusable
            // root swallows the click and the window cannot be dragged.
            .occlude()
            .window_control_area(WindowControlArea::Drag)
            .flex_1()
            .min_w_0()
            .h_full()
            .pt(px(metrics::TAB_STRIP_HEIGHT - metrics::TAB_HEIGHT))
            .pl(px(8.))
            .pr(px(metrics::DRAG_RESERVE))
            .flex()
            .flex_row()
            .items_end()
            .child(
                div()
                    .id("tabs")
                    // The container, not each tab, blocks the drag region beneath: a blocking
                    // tab would also hide the wheel from this scrolling container.
                    .occlude()
                    .flex()
                    .flex_row()
                    .items_end()
                    .min_w_0()
                    .overflow_x_scroll()
                    .track_scroll(&self.scroll)
                    .children(children),
            )
            .child(new_tab);

        let strip = div()
            .id("tab-strip")
            .relative()
            .flex_none()
            .w_full()
            .h(px(metrics::TAB_STRIP_HEIGHT))
            .bg(p.chrome)
            .flex()
            .flex_row();
        // The controls sit at whichever end `window_controls::SIDE` says.
        let strip = match SIDE {
            Side::Right => strip.child(drag).child(WindowControls),
            Side::Left => strip.child(WindowControls).child(drag),
        };
        // A thin invisible band at the very top that blocks the drag region and the window
        // buttons beneath it. GPUI only offers the top resize border when no window-control
        // area matches, so without this the whole strip, up to y=0, would be "caption" and the
        // window could not be resized from its top edge.
        strip.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(RESIZE_BAND))
                .occlude(),
        )
    }
}

/// The 16px picture at the start of a tab: state first, then the page's own icon.
/// The icon, dimmed while the tab has no live page (suspended or discarded).
fn tab_icon(tab: &TabItem, p: &Palette) -> AnyElement {
    let icon = tab_icon_of(tab, p);
    if tab.dimmed {
        div().opacity(0.5).child(icon).into_any_element()
    } else {
        icon
    }
}

fn tab_icon_of(tab: &TabItem, p: &Palette) -> AnyElement {
    if tab.crashed {
        Icon::CircleAlert.svg(16., p.danger).into_any_element()
    } else if tab.loading {
        Icon::LoaderCircle
            .svg(14., p.accent)
            .with_animation(
                SharedString::from(format!("tab-spin-{}", tab.id.0)),
                Animation::new(Duration::from_millis(900)).repeat(),
                |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
            )
            .into_any_element()
    } else if let Some(favicon) = &tab.favicon {
        gpui::img(favicon.clone())
            .size(px(16.))
            .flex_none()
            .into_any_element()
    } else {
        // No favicon (yet): a quiet globe.
        Icon::Globe.svg(16., p.text_3).into_any_element()
    }
}

/// The speaker shown while a tab plays sound or is muted; clicking it toggles mute.
fn speaker(tab: &TabItem, p: &Palette, on_toggle: TabCallback) -> Option<AnyElement> {
    if !tab.audible && !tab.muted {
        return None;
    }
    let id = tab.id;
    let icon = if tab.muted {
        Icon::VolumeX
    } else {
        Icon::Volume2
    };
    let hover = p.hover;
    Some(
        div()
            .id(SharedString::from(format!("tab-audio-{}", id.0)))
            .flex_none()
            .size(px(metrics::TAB_CLOSE_BUTTON))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(metrics::RADIUS_SM))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                on_toggle(id, window, cx);
            })
            .child(icon.svg(metrics::ICON_TAB_CLOSE, p.text_2))
            .into_any_element(),
    )
}

fn close_button(
    tab: &TabItem,
    p: &Palette,
    group: &SharedString,
    on_close: TabCallback,
) -> AnyElement {
    let id = tab.id;
    let button_group: SharedString = format!("tab-close-{}", id.0).into();
    let (hover, hover_text) = (p.hover, p.text);
    div()
        .id(button_group.clone())
        .group(button_group.clone())
        .flex_none()
        .size(px(metrics::TAB_CLOSE_BUTTON))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(metrics::RADIUS_SM))
        .cursor_pointer()
        // Always visible on the active tab, only on hover for the others.
        .when(!tab.active, |d| {
            d.invisible().group_hover(group.clone(), |s| s.visible())
        })
        .hover(move |s| s.bg(hover))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_close(id, window, cx);
        })
        .child(
            Icon::X
                .svg(metrics::ICON_TAB_CLOSE, p.text_2)
                .group_hover(button_group, move |s| s.text_color(hover_text)),
        )
        .into_any_element()
}

fn tab_element(
    tab: &TabItem,
    index: usize,
    separator: bool,
    p: &Palette,
    callbacks: &TabStripCallbacks,
) -> impl IntoElement {
    let id = tab.id;
    let active = tab.active;
    let pinned = tab.pinned;
    let group: SharedString = format!("tab-{}", id.0).into();

    let activate = callbacks.activate.clone();
    let close = callbacks.close.clone();
    let move_to = callbacks.move_to.clone();
    let hover = callbacks.hover.clone();
    let menu = callbacks.menu.clone();

    let base = div()
        .id(group.clone())
        .group(group.clone())
        .relative()
        .h(px(metrics::TAB_HEIGHT))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .when(active, |d| d.bg(p.raised).rounded_t(px(metrics::RADIUS_LG)))
        // Inactive hover: a rounded wash inset 3px from the top and sides.
        .when(!active, |d| {
            let wash = p.hover;
            d.child(
                div()
                    .absolute()
                    .top(px(3.))
                    .left(px(3.))
                    .right(px(3.))
                    .bottom(px(0.))
                    .rounded_t(px(metrics::RADIUS_MD))
                    .group_hover(group.clone(), move |s| s.bg(wash)),
            )
        })
        .when(separator, |d| {
            d.child(
                div()
                    .absolute()
                    .right_0()
                    .bottom(px(9.))
                    .w(px(1.))
                    .h(px(18.))
                    .bg(p.border_strong),
            )
        })
        .on_click(move |_, window, cx| activate(id, window, cx))
        .on_mouse_down(MouseButton::Middle, move |_, window, cx| {
            close(id, window, cx)
        })
        .on_mouse_down(
            MouseButton::Right,
            move |event: &MouseDownEvent, window, cx| menu(id, event.position, window, cx),
        )
        .on_hover(move |inside, window, cx| hover(id, *inside, window, cx))
        .on_drag(DraggedTab(id), |_, _, _, cx| {
            cx.new(|_: &mut Context<Empty>| Empty)
        })
        // Reorder as the pointer passes over the strip: whichever tab it is in takes the
        // dragged tab's place.
        .on_drag_move(move |event: &DragMoveEvent<DraggedTab>, window, cx| {
            let dragged = event.drag(cx).0;
            if dragged != id && event.bounds.contains(&event.event.position) {
                move_to(dragged, index, window, cx);
            }
        });

    if pinned {
        // Icon only; the speaker, when there is one, takes the icon's place.
        return base
            .flex_none()
            .w(px(metrics::TAB_PINNED_WIDTH))
            .justify_center()
            .child(
                speaker(tab, p, callbacks.toggle_mute.clone()).unwrap_or_else(|| tab_icon(tab, p)),
            );
    }

    let title = div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_size(px(type_scale::UI_M))
        .text_color(if active { p.text } else { p.text_2 })
        .when(active, |d| d.font_weight(FontWeight::MEDIUM))
        .when(!active, |d| {
            let hover_text = p.text;
            d.group_hover(group.clone(), move |s| s.text_color(hover_text))
        })
        .child(tab.title.clone());

    base.flex_shrink()
        .w(px(metrics::TAB_MAX_WIDTH))
        .min_w(px(metrics::TAB_MIN_WIDTH))
        .pl(px(12.))
        .pr(px(8.))
        .child(
            div()
                .flex_none()
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .child(tab_icon(tab, p)),
        )
        .child(title)
        .children(speaker(tab, p, callbacks.toggle_mute.clone()))
        .child(close_button(tab, p, &group, callbacks.close.clone()))
}
