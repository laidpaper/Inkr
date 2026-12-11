//! The settings page (`inkr://settings`). A view of a snapshot it is given; every change is an
//! event, and it knows nothing about where settings live.

use gpui::{
    div, prelude::*, px, AnyElement, Context, ElementId, Entity, EventEmitter, IntoElement, Render,
    SharedString, Subscription, Window,
};
use gpui_component::input::{Input, InputEvent, InputState};
use inkr_core::{
    next_step, SearchEngine, Settings, StartupChoice, ThemeChoice, DISCARD_MINUTES, LIVE_TABS,
    SUSPEND_SECONDS,
};

use crate::theme::{self, metrics, type_scale, Palette, PaletteExt as _};

const CONTENT_WIDTH: f32 = 720.0;
const LABEL_WIDTH: f32 = 210.0;

/// What the page shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingsSnapshot {
    pub settings: Settings,
    pub blocking: bool,
    pub strip_trackers: bool,
    pub ask_where: bool,
    /// Where downloads go now.
    pub download_folder: SharedString,
    /// Each filter list and whether it is used.
    pub lists: Vec<(SharedString, bool)>,
    /// A private run changes nothing.
    pub private: bool,
    /// Whether the engines of this run draw with the graphics card (the setting applies at a
    /// restart, so it can differ).
    pub graphics_at_start: bool,
    /// This build's version, shown beside the update switch.
    pub version: SharedString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsEvent {
    Startup(StartupChoice),
    Theme(ThemeChoice),
    Search(SearchEngine),
    Homepage(String),
    SuspendAfter(u32),
    DiscardAfter(u32),
    LiveTabs(u32),
    Blocking(bool),
    StripTrackers(bool),
    AskWhere(bool),
    ChooseDownloadFolder,
    ResetDownloadFolder,
    List { name: String, on: bool },
    ClearData,
    MakeDefault,
    GraphicsAcceleration(bool),
    CheckForUpdates(bool),
    CheckNow,
    OpenCrashFolder,
}

pub struct SettingsPage {
    shown: SettingsSnapshot,
    homepage: Entity<InputState>,
    /// Waiting to be put into the field (which needs the window).
    homepage_text: Option<SharedString>,
    _subscription: Subscription,
}

impl EventEmitter<SettingsEvent> for SettingsPage {}

impl SettingsPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let homepage = cx.new(|cx| InputState::new(window, cx).placeholder("https://"));
        let subscription = cx.subscribe_in(
            &homepage,
            window,
            |this: &mut Self, input: &Entity<InputState>, event: &InputEvent, _, cx| {
                // Saved when the user is done with the field, not at every letter.
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    let text = input.read(cx).value().trim().to_owned();
                    if text != this.shown.settings.homepage {
                        cx.emit(SettingsEvent::Homepage(text));
                    }
                }
            },
        );
        Self {
            shown: SettingsSnapshot::default(),
            homepage,
            homepage_text: Some(SharedString::default()),
            _subscription: subscription,
        }
    }

    pub fn set(&mut self, snapshot: SettingsSnapshot, cx: &mut Context<Self>) {
        if self.shown.settings.homepage != snapshot.settings.homepage {
            self.homepage_text = Some(snapshot.settings.homepage.clone().into());
        }
        if self.shown != snapshot {
            self.shown = snapshot;
            cx.notify();
        }
    }

    /// A small rounded button; `chosen` marks the current one of a group.
    fn pill(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        chosen: bool,
        event: SettingsEvent,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ready = !self.shown.private;
        let hover = p.hover;
        div()
            .id(id)
            .flex_none()
            .h(px(30.))
            .px(px(12.))
            .rounded(px(15.))
            .border_1()
            .border_color(if chosen { p.accent } else { p.border })
            .when(chosen, |d| d.bg(p.accent_soft))
            .flex()
            .items_center()
            .text_color(if chosen { p.text } else { p.text_2 })
            .when(ready, |d| {
                d.cursor_pointer()
                    .when(!chosen, |d| d.hover(move |s| s.bg(hover)))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(event.clone())))
            })
            .child(label.into())
            .into_any_element()
    }

    fn switch(
        &self,
        id: impl Into<ElementId>,
        on: bool,
        event: impl Fn(bool) -> SettingsEvent,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.pill(id, if on { "On" } else { "Off" }, on, event(!on), p, cx)
    }

    fn stepper(
        &self,
        id: &'static str,
        value: String,
        (steps, current): (&[u32], u32),
        event: fn(u32) -> SettingsEvent,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let down = self.pill(
            (id, 0usize),
            "−",
            false,
            event(next_step(steps, current, false)),
            p,
            cx,
        );
        let up = self.pill(
            (id, 1usize),
            "+",
            false,
            event(next_step(steps, current, true)),
            p,
            cx,
        );
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(down)
            .child(div().w(px(96.)).flex().justify_center().child(value))
            .child(up)
            .into_any_element()
    }
}

fn heading(text: &'static str) -> AnyElement {
    div()
        .pt(px(16.))
        .font_family(theme::SERIF)
        .text_size(px(type_scale::BODY_SERIF))
        .child(text)
        .into_any_element()
}

fn row(label: &'static str, control: impl IntoElement, p: &Palette) -> AnyElement {
    div()
        .min_h(px(38.))
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .w(px(LABEL_WIDTH))
                .flex_none()
                .text_color(p.text_2)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .child(control),
        )
        .into_any_element()
}

fn group(items: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .children(items)
        .into_any_element()
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(text) = self.homepage_text.take() {
            self.homepage
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
        let p = cx.palette().clone();
        let shown = self.shown.clone();
        let s = &shown.settings;

        let startup = [
            ("Last time's tabs", StartupChoice::Restore),
            ("A new tab", StartupChoice::NewTab),
            ("The homepage", StartupChoice::Homepage),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (label, choice))| {
            let event = SettingsEvent::Startup(choice);
            self.pill(("startup", i), label, s.startup == choice, event, &p, cx)
        })
        .collect();
        let search = SearchEngine::ALL
            .into_iter()
            .enumerate()
            .map(|(i, engine)| {
                let chosen = s.search_engine == engine;
                let event = SettingsEvent::Search(engine);
                self.pill(("search", i), engine.name(), chosen, event, &p, cx)
            })
            .collect();
        let theme_pills = [
            ("As Windows", ThemeChoice::System),
            ("Light", ThemeChoice::Light),
            ("Dark", ThemeChoice::Dark),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (label, choice))| {
            let event = SettingsEvent::Theme(choice);
            self.pill(("theme", i), label, s.theme == choice, event, &p, cx)
        })
        .collect();

        let homepage = div()
            .w(px(360.))
            .h(px(32.))
            .rounded(px(metrics::RADIUS_MD))
            .bg(p.field)
            .border_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .child(
                Input::new(&self.homepage)
                    .appearance(false)
                    .bordered(false)
                    .disabled(shown.private),
            );

        let blocking = self.switch("blocking", shown.blocking, SettingsEvent::Blocking, &p, cx);
        let trackers = self.switch(
            "trackers",
            shown.strip_trackers,
            SettingsEvent::StripTrackers,
            &p,
            cx,
        );
        let lists: Vec<AnyElement> = shown
            .lists
            .iter()
            .enumerate()
            .map(|(i, (name, on))| {
                let event = SettingsEvent::List {
                    name: name.to_string(),
                    on: !on,
                };
                self.pill(("list", i), list_label(name), *on, event, &p, cx)
            })
            .collect();
        let clear = self.pill(
            "clear-data",
            "Clear browsing data…",
            false,
            SettingsEvent::ClearData,
            &p,
            cx,
        );

        let suspend = self.stepper(
            "suspend",
            duration_label(s.suspend_after_secs),
            (&SUSPEND_SECONDS, s.suspend_after_secs),
            SettingsEvent::SuspendAfter,
            &p,
            cx,
        );
        let discard = self.stepper(
            "discard",
            duration_label(s.discard_after_mins.saturating_mul(60)),
            (&DISCARD_MINUTES, s.discard_after_mins),
            SettingsEvent::DiscardAfter,
            &p,
            cx,
        );
        let graphics_on = s.graphics_acceleration.unwrap_or(shown.graphics_at_start);
        let graphics_switch = self.switch(
            "graphics",
            graphics_on,
            SettingsEvent::GraphicsAcceleration,
            &p,
            cx,
        );
        let graphics = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(graphics_switch)
            .when(graphics_on != shown.graphics_at_start, |d| {
                d.child(
                    div()
                        .text_size(px(type_scale::UI_S))
                        .text_color(p.text_3)
                        .child("Restart Inkr to apply"),
                )
            });
        let live = self.stepper(
            "live",
            format!("{} tabs", s.max_live_tabs),
            (&LIVE_TABS, s.max_live_tabs),
            SettingsEvent::LiveTabs,
            &p,
            cx,
        );

        let choose = self.pill(
            "download-folder",
            "Change…",
            false,
            SettingsEvent::ChooseDownloadFolder,
            &p,
            cx,
        );
        let reset = s.download_folder.is_some().then(|| {
            self.pill(
                "download-reset",
                "Use Downloads",
                false,
                SettingsEvent::ResetDownloadFolder,
                &p,
                cx,
            )
        });
        let folder = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .max_w(px(280.))
                    .truncate()
                    .child(shown.download_folder.clone()),
            )
            .child(choose)
            .children(reset);
        let ask = self.switch(
            "ask-where",
            shown.ask_where,
            SettingsEvent::AskWhere,
            &p,
            cx,
        );
        let updates_switch = self.switch(
            "updates",
            s.check_for_updates,
            SettingsEvent::CheckForUpdates,
            &p,
            cx,
        );
        let check_now = self.pill(
            "check-now",
            "Check now",
            false,
            SettingsEvent::CheckNow,
            &p,
            cx,
        );
        let updates = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(updates_switch)
            .child(check_now)
            .child(
                div()
                    .text_size(px(type_scale::UI_S))
                    .text_color(p.text_3)
                    .child(format!("Inkr {}", shown.version)),
            );
        let crash_folder = self.pill(
            "crash-folder",
            "Open folder",
            false,
            SettingsEvent::OpenCrashFolder,
            &p,
            cx,
        );
        let default_browser = self.pill(
            "make-default",
            "Open Windows default apps…",
            false,
            SettingsEvent::MakeDefault,
            &p,
            cx,
        );

        div()
            .id("settings-page")
            .flex_1()
            .w_full()
            .min_h_0()
            .overflow_y_scroll()
            .bg(p.raised)
            .flex()
            .flex_col()
            .items_center()
            .font_family(theme::SANS)
            .text_color(p.text)
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .max_w(px(CONTENT_WIDTH))
                    .px(px(16.))
                    .pt(px(40.))
                    .pb(px(48.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .font_family(theme::SERIF)
                            .text_size(px(type_scale::TITLE))
                            .child("Settings"),
                    )
                    .when(shown.private, |d| {
                        d.child(
                            div()
                                .text_color(p.text_2)
                                .child("Settings are changed in a normal window."),
                        )
                    })
                    .child(heading("General"))
                    .child(row("On start", group(startup), &p))
                    .child(row("Homepage (Alt+Home)", homepage, &p))
                    .child(row("Search with", group(search), &p))
                    .child(row("Default browser", default_browser, &p))
                    .child(row("Check for updates daily", updates, &p))
                    .child(row("Crash reports (never sent)", crash_folder, &p))
                    .child(heading("Appearance"))
                    .child(row("Theme", group(theme_pills), &p))
                    .child(heading("Privacy"))
                    .child(row("Block ads and trackers", blocking, &p))
                    .child(row("Remove link trackers", trackers, &p))
                    .child(row("Filter lists (after a restart)", group(lists), &p))
                    .child(row("History, cookies, cache", clear, &p))
                    .child(heading("Performance"))
                    .child(row("Suspend a hidden tab after", suspend, &p))
                    .child(row("Unload a hidden tab after", discard, &p))
                    .child(row("Keep loaded at most", live, &p))
                    .child(row("Use graphics acceleration", graphics, &p))
                    .child(heading("Downloads"))
                    .child(row("Save to", folder, &p))
                    .child(row("Ask where to save each file", ask, &p)),
            )
    }
}

/// A filter list's name as people know it.
fn list_label(name: &str) -> SharedString {
    match name {
        "easylist" => "EasyList".into(),
        "easyprivacy" => "EasyPrivacy".into(),
        "ublock-filters" => "uBlock".into(),
        "ublock-quick-fixes" => "uBlock fixes".into(),
        other => other.to_owned().into(),
    }
}

/// `90 s`, `5 min`, `4 h`.
fn duration_label(seconds: u32) -> String {
    match seconds {
        s if s < 60 || s % 60 != 0 => format!("{s} s"),
        s if s < 3600 || s % 3600 != 0 => format!("{} min", s / 60),
        s => format!("{} h", s / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_naturally() {
        for (seconds, label) in [
            (15, "15 s"),
            (60, "1 min"),
            (900, "15 min"),
            (14_400, "4 h"),
        ] {
            assert_eq!(duration_label(seconds), label);
        }
    }
}
