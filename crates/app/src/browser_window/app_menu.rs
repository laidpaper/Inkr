//! The browser menu (the "…" button): windows, profiles, the browser's own pages and the few
//! switches there are until a settings page exists (P8).

use gpui::{point, px, Context, Window};
use inkr_core::{InternalPage, LaunchOptions, DEFAULT_PROFILE_ID};
use inkr_ui::{context_menu::MenuItem, theme::metrics, toolbar::ProfileChip};

use super::BrowserWindow;
use crate::{app_windows, downloads, profile, session::Startup, shields};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Command {
    NewWindow,
    NewPrivateWindow,
    Profile(String),
    NewProfile,
    History,
    Bookmarks,
    Downloads,
    ClearData,
    Extensions,
    ToggleBlocking,
    ToggleStripTracking,
    ToggleAskWhere,
    Settings,
}

/// The toolbar chip and the window title suffix: who this process browses as. Nothing to say for
/// the default profile while it is the only one.
pub(super) fn identity() -> (Option<ProfileChip>, String) {
    let info = profile::current();
    if profile::is_private() {
        let label = if info.id == DEFAULT_PROFILE_ID {
            "Private".to_owned()
        } else {
            format!("Private · {}", info.name)
        };
        let suffix = format!(" ({label})");
        // The violet of the private palette.
        let chip = ProfileChip {
            label: label.into(),
            color: 3,
        };
        return (Some(chip), suffix);
    }
    if info.id == DEFAULT_PROFILE_ID && profile::all().all().len() <= 1 {
        return (None, String::new());
    }
    let suffix = format!(" ({})", info.name);
    let chip = ProfileChip {
        label: info.name.into(),
        color: info.color,
    };
    (Some(chip), suffix)
}

fn item(label: impl Into<String>, separator_before: bool) -> MenuItem {
    MenuItem {
        label: label.into().into(),
        enabled: true,
        separator_before,
    }
}

impl BrowserWindow {
    pub(super) fn open_app_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut entries = vec![
            (item("New window", false), Command::NewWindow),
            (item("New private window", false), Command::NewPrivateWindow),
        ];
        let current = profile::options().profile;
        for (index, info) in profile::all().all().iter().enumerate() {
            let mark = if info.id == current && !profile::is_private() {
                "✓ "
            } else {
                ""
            };
            entries.push((
                item(format!("{mark}{}", info.name), index == 0),
                Command::Profile(info.id.clone()),
            ));
        }
        entries.push((item("New profile", false), Command::NewProfile));
        entries.push((item("History", true), Command::History));
        entries.push((item("Bookmarks", false), Command::Bookmarks));
        entries.push((item("Downloads", false), Command::Downloads));
        entries.push((item("Clear browsing data", false), Command::ClearData));
        entries.push((item("Extensions", false), Command::Extensions));
        let blocking = if shields::is_on(cx) {
            "✓ Block ads and trackers"
        } else {
            "Block ads and trackers"
        };
        entries.push((item(blocking, true), Command::ToggleBlocking));
        let strip = if shields::strips_tracking(cx) {
            "✓ Remove link trackers"
        } else {
            "Remove link trackers"
        };
        entries.push((item(strip, false), Command::ToggleStripTracking));
        let ask = if downloads::model(cx).read(cx).asks_where() {
            "✓ Ask where to save downloads"
        } else {
            "Ask where to save downloads"
        };
        entries.push((item(ask, false), Command::ToggleAskWhere));
        entries.push((item("Settings", true), Command::Settings));

        let (items, commands): (Vec<_>, Vec<_>) = entries.into_iter().unzip();
        let at = point(
            window.viewport_size().width - px(metrics::MENU_WIDTH + 10.),
            px(metrics::TAB_STRIP_HEIGHT + metrics::TOOLBAR_HEIGHT - 4.),
        );
        self.open_popup_menu(at, items, window, cx, move |this, index, window, cx| {
            if let Some(command) = commands.get(index) {
                this.run_menu_command(command, window, cx);
            }
        });
    }

    fn run_menu_command(&mut self, command: &Command, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            Command::NewWindow => self.new_window(window, cx),
            Command::NewPrivateWindow => self.new_private_window(window, cx),
            Command::Profile(id) => {
                if *id == profile::options().profile && !profile::is_private() {
                    self.new_window(window, cx);
                } else {
                    start_process(LaunchOptions {
                        profile: id.clone(),
                        ..LaunchOptions::default()
                    });
                }
            }
            Command::NewProfile => {
                if let Err(e) = profile::create_and_open() {
                    tracing::error!(error = %format!("{e:#}"), "could not create a profile");
                }
                // This window may now have to say whose it is.
                (self.profile_chip, self.title_suffix) = identity();
                self.sync_chrome(window, cx);
            }
            Command::History => self.open_internal(InternalPage::History, window, cx),
            Command::Bookmarks => self.open_internal(InternalPage::Bookmarks, window, cx),
            Command::Downloads => self.open_internal(InternalPage::Downloads, window, cx),
            Command::ClearData => self.open_internal(InternalPage::ClearData, window, cx),
            Command::Extensions => self.open_internal(InternalPage::Extensions, window, cx),
            Command::ToggleBlocking => self.set_blocking(!shields::is_on(cx), window, cx),
            Command::ToggleStripTracking => {
                shields::set_strips_tracking(cx, !shields::strips_tracking(cx));
            }
            Command::Settings => self.open_internal(InternalPage::Settings, window, cx),
            Command::ToggleAskWhere => downloads::model(cx).update(cx, |m, cx| {
                m.set_asks_where(!m.asks_where(), cx);
            }),
        }
    }

    /// Another window of this process: same profile, private if this one is.
    pub(super) fn new_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bounds = app_windows::cascaded(window.bounds());
        // Deferred: a window cannot be opened while this one is handling an event.
        cx.defer(move |cx| {
            if let Err(e) = app_windows::open(cx, Some(bounds), Startup::Blank) {
                tracing::error!(error = %e, "failed to open a new window");
            }
        });
    }

    pub(super) fn new_private_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if profile::is_private() {
            self.new_window(window, cx);
        } else {
            start_process(LaunchOptions {
                profile: profile::options().profile,
                private: true,
                ..LaunchOptions::default()
            });
        }
    }
}

fn start_process(options: LaunchOptions) {
    if let Err(e) = profile::spawn(&options) {
        tracing::error!(error = %format!("{e:#}"), "could not start another process");
    }
}
