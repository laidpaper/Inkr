//! The "Clear browsing data" page (`inkr://clear-data`): how far back, what kinds, one button. A
//! view that emits the choice; it knows nothing about the database or the engine.

use gpui::{
    div, prelude::*, px, AnyElement, Context, EventEmitter, IntoElement, Render, SharedString,
    Window,
};
use inkr_core::{ClearKinds, ClearPeriod};

use crate::theme::{self, metrics, type_scale, Palette, PaletteExt as _};

const CONTENT_WIDTH: f32 = 560.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearDataEvent {
    Clear(ClearPeriod, ClearKinds),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClearStatus {
    Idle,
    Working,
    Done,
    Failed(SharedString),
}

pub struct ClearDataPage {
    period: ClearPeriod,
    kinds: ClearKinds,
    status: ClearStatus,
}

impl EventEmitter<ClearDataEvent> for ClearDataPage {}

impl Default for ClearDataPage {
    fn default() -> Self {
        Self {
            period: ClearPeriod::LastHour,
            kinds: ClearKinds::default(),
            status: ClearStatus::Idle,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    History,
    Cookies,
    Cache,
    Downloads,
}

impl ClearDataPage {
    pub fn set_status(&mut self, status: ClearStatus, cx: &mut Context<Self>) {
        self.status = status;
        cx.notify();
    }

    /// Starts again from the defaults (the page is being opened).
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        if self.status != ClearStatus::Working {
            *self = Self::default();
            cx.notify();
        }
    }

    fn flag(kinds: &mut ClearKinds, kind: Kind) -> &mut bool {
        match kind {
            Kind::History => &mut kinds.history,
            Kind::Cookies => &mut kinds.cookies,
            Kind::Cache => &mut kinds.cache,
            Kind::Downloads => &mut kinds.downloads,
        }
    }

    fn period_pill(&self, index: usize, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let period = ClearPeriod::ALL[index];
        let on = self.period == period;
        let hover = p.hover;
        div()
            .id(("clear-period", index))
            .h(px(32.))
            .px(px(14.))
            .rounded(px(16.))
            .border_1()
            .border_color(if on { p.accent } else { p.border })
            .when(on, |d| d.bg(p.accent_soft))
            .when(!on, |d| d.hover(move |s| s.bg(hover)))
            .flex()
            .items_center()
            .cursor_pointer()
            .text_color(if on { p.text } else { p.text_2 })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.period = period;
                this.status = ClearStatus::Idle;
                cx.notify();
            }))
            .child(period.label())
            .into_any_element()
    }

    fn kind_row(
        &self,
        id: &'static str,
        label: &'static str,
        kind: Kind,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut kinds = self.kinds;
        let on = *Self::flag(&mut kinds, kind);
        let hover = p.hover;
        let mark = div()
            .flex_none()
            .size(px(18.))
            .rounded(px(5.))
            .border_1()
            .border_color(if on { p.accent } else { p.border_strong })
            .flex()
            .items_center()
            .justify_center()
            .when(on, |d| {
                d.bg(p.accent)
                    .text_color(p.on_accent)
                    .text_size(px(type_scale::UI_S))
                    .child("✓")
            });
        div()
            .id(id)
            .h(px(40.))
            .px(px(8.))
            .rounded(px(metrics::RADIUS_SM))
            .flex()
            .items_center()
            .gap(px(12.))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                let flag = Self::flag(&mut this.kinds, kind);
                *flag = !*flag;
                this.status = ClearStatus::Idle;
                cx.notify();
            }))
            .child(mark)
            .child(label)
            .into_any_element()
    }
}

impl Render for ClearDataPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette().clone();
        let ready = self.kinds.any() && self.status != ClearStatus::Working;
        let status: SharedString = match &self.status {
            ClearStatus::Idle => "".into(),
            ClearStatus::Working => "Clearing…".into(),
            ClearStatus::Done => "Cleared.".into(),
            ClearStatus::Failed(message) => format!("Could not clear: {message}").into(),
        };
        let periods: Vec<AnyElement> = (0..ClearPeriod::ALL.len())
            .map(|i| self.period_pill(i, &p, cx))
            .collect();
        let kinds = [
            ("clear-history", "Browsing history", Kind::History),
            ("clear-cookies", "Cookies and site data", Kind::Cookies),
            ("clear-cache", "Cached files", Kind::Cache),
            ("clear-downloads", "List of downloads", Kind::Downloads),
        ]
        .map(|(id, label, kind)| self.kind_row(id, label, kind, &p, cx));
        let button = div()
            .id("clear-now")
            .h(px(38.))
            .px(px(20.))
            .rounded(px(19.))
            .bg(if ready { p.accent } else { p.hover })
            .text_color(if ready { p.on_accent } else { p.text_3 })
            .flex()
            .items_center()
            .when(ready, |d| {
                d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                    this.status = ClearStatus::Working;
                    cx.emit(ClearDataEvent::Clear(this.period, this.kinds));
                    cx.notify();
                }))
            })
            .child("Clear data");

        div()
            .id("clear-data-page")
            .flex_1()
            .w_full()
            .min_h_0()
            .bg(p.raised)
            .flex()
            .flex_col()
            .items_center()
            .font_family(theme::SANS)
            .text_color(p.text)
            .child(
                div()
                    .w_full()
                    .max_w(px(CONTENT_WIDTH))
                    .px(px(16.))
                    .pt(px(40.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .font_family(theme::SERIF)
                            .text_size(px(type_scale::TITLE))
                            .child("Clear browsing data"),
                    )
                    .child(div().flex().gap(px(8.)).children(periods))
                    .child(div().flex().flex_col().children(kinds))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(16.))
                            .child(button)
                            .child(div().text_color(p.text_2).child(status)),
                    ),
            )
    }
}
