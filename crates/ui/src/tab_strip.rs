//! The tab strip (spec §5 "Tab"). Pure view: takes tab data and callbacks, no engine knowledge.

use std::{rc::Rc, sync::Arc, time::Duration};

use gpui::{
    div, percentage, prelude::*, px, Animation, AnimationExt as _, AnyElement, App, FontWeight,
    IntoElement, MouseButton, RenderOnce, SharedString, Transformation, Window, WindowControlArea,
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
    /// Decoded favicon, if the page has one.
    pub favicon: Option<Arc<gpui::Image>>,
}

pub type TabCallback = Rc<dyn Fn(TabId, &mut Window, &mut App)>;
pub type Callback = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct TabStrip {
    tabs: Vec<TabItem>,
    on_activate: TabCallback,
    on_close: TabCallback,
    on_new: Callback,
}

impl TabStrip {
    pub fn new(
        tabs: Vec<TabItem>,
        on_activate: TabCallback,
        on_close: TabCallback,
        on_new: Callback,
    ) -> Self {
        Self {
            tabs,
            on_activate,
            on_close,
            on_new,
        }
    }
}

impl RenderOnce for TabStrip {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette().clone();
        let count = self.tabs.len();

        let mut children: Vec<AnyElement> = Vec::with_capacity(count * 2);
        for (i, tab) in self.tabs.iter().enumerate() {
            children.push(
                tab_element(tab, &p, self.on_activate.clone(), self.on_close.clone())
                    .into_any_element(),
            );
            // A hairline between two neighbouring inactive tabs.
            let next_active = self.tabs.get(i + 1).is_some_and(|t| t.active);
            if !tab.active && !next_active && i + 1 < count {
                children.push(
                    div()
                        .flex_none()
                        .w(px(1.))
                        .h(px(18.))
                        .mb(px(9.))
                        .bg(p.border_strong)
                        .into_any_element(),
                );
            }
        }

        let on_new = self.on_new;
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
            .flex()
            .flex_row()
            .items_end()
            .child(
                div()
                    .id("tabs")
                    .flex()
                    .flex_row()
                    .items_end()
                    .min_w_0()
                    .overflow_x_scroll()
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

fn tab_element(
    tab: &TabItem,
    p: &Palette,
    on_activate: TabCallback,
    on_close: TabCallback,
) -> impl IntoElement {
    let id = tab.id;
    let active = tab.active;
    let group: SharedString = format!("tab-{}", id.0).into();

    let favicon = if tab.crashed {
        Icon::CircleAlert.svg(16., p.danger).into_any_element()
    } else if tab.loading {
        Icon::LoaderCircle
            .svg(14., p.accent)
            .with_animation(
                SharedString::from(format!("tab-spin-{}", id.0)),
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
    };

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

    let close = div()
        .id(SharedString::from(format!("tab-close-{}", id.0)))
        .flex_none()
        .size(px(metrics::TAB_CLOSE_BUTTON))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(metrics::RADIUS_SM))
        .cursor_pointer()
        // Always visible on the active tab, only on hover for the others.
        .when(!active, |d| {
            d.invisible().group_hover(group.clone(), |s| s.visible())
        })
        .hover(|s| s.bg(p.hover))
        .on_click({
            let on_close = on_close.clone();
            move |_, window, cx| {
                cx.stop_propagation();
                on_close(id, window, cx);
            }
        })
        .child(Icon::X.svg(metrics::ICON_TAB_CLOSE, p.text_2));

    div()
        .id(SharedString::from(format!("tab-{}", id.0)))
        .group(group.clone())
        // Blocks the drag region beneath, so clicks reach the tab (ADR-005).
        .occlude()
        .relative()
        .flex_shrink()
        .w(px(metrics::TAB_MAX_WIDTH))
        .min_w(px(metrics::TAB_MIN_WIDTH))
        .h(px(metrics::TAB_HEIGHT))
        .pl(px(12.))
        .pr(px(8.))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .when(active, |d| d.bg(p.raised).rounded_t(px(metrics::RADIUS_LG)))
        // Inactive hover: a rounded wash inset 3px from the top and sides.
        .when(!active, |d| {
            let hover = p.hover;
            d.child(
                div()
                    .absolute()
                    .top(px(3.))
                    .left(px(3.))
                    .right(px(3.))
                    .bottom(px(0.))
                    .rounded_t(px(metrics::RADIUS_MD))
                    .group_hover(group.clone(), move |s| s.bg(hover)),
            )
        })
        .on_click({
            let on_activate = on_activate.clone();
            move |_, window, cx| on_activate(id, window, cx)
        })
        .on_mouse_down(MouseButton::Middle, move |_, window, cx| {
            on_close(id, window, cx)
        })
        .child(
            div()
                .flex_none()
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .child(favicon),
        )
        .child(title)
        .child(close)
}
