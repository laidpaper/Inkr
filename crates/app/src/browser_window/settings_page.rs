//! The settings page's side of the window: what it shows, what its changes do, and applying
//! settings that take effect at once.

use gpui::{Context, Entity, PathPromptOptions, Window};
use inkr_core::{url_input::resolve, InternalPage};
use inkr_ui::settings_page::{SettingsEvent, SettingsPage, SettingsSnapshot};

use super::BrowserWindow;
use crate::{downloads, profile, settings, shields};

impl BrowserWindow {
    pub(super) fn settings_snapshot(&self, cx: &Context<Self>) -> SettingsSnapshot {
        let current = settings::get(cx);
        let folder = downloads::folder(cx)
            .map(|f| f.display().to_string())
            .unwrap_or_default();
        let lists = inkr_blocker::default_sources()
            .into_iter()
            .map(|source| {
                let on = !current.lists_off.contains(&source.name);
                (source.name.into(), on)
            })
            .collect();
        SettingsSnapshot {
            blocking: shields::is_on(cx),
            strip_trackers: shields::strips_tracking(cx),
            ask_where: downloads::model(cx).read(cx).asks_where(),
            download_folder: folder.into(),
            lists,
            private: profile::is_private(),
            graphics_at_start: crate::graphics::at_start(cx),
            version: env!("CARGO_PKG_VERSION").into(),
            settings: current,
        }
    }

    pub(super) fn refresh_settings_page(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.settings_snapshot(cx);
        self.settings_page
            .update(cx, |page, cx| page.set(snapshot, cx));
    }

    /// The settings changed (here or in another window): take on what applies at once.
    pub(super) fn settings_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        inkr_ui::theme::apply(window, cx);
        self.lifecycle_policy = crate::lifecycle_policy(cx);
        self.refresh_settings_page(cx);
        cx.notify();
    }

    pub(super) fn on_settings_event(
        &mut self,
        _page: &Entity<SettingsPage>,
        event: &SettingsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if profile::is_private() {
            return;
        }
        match event.clone() {
            SettingsEvent::Startup(choice) => settings::update(cx, |s| s.startup = choice),
            SettingsEvent::Theme(choice) => settings::update(cx, |s| s.theme = choice),
            SettingsEvent::Search(engine) => settings::update(cx, |s| s.search_engine = engine),
            SettingsEvent::Homepage(text) => {
                // Stored as an address, so that "example.com" works as it does in the bar.
                let template = settings::get(cx).search_engine.template();
                let address = resolve(&text, template);
                settings::update(cx, |s| s.homepage = address);
            }
            SettingsEvent::SuspendAfter(v) => settings::update(cx, |s| s.suspend_after_secs = v),
            SettingsEvent::DiscardAfter(v) => settings::update(cx, |s| s.discard_after_mins = v),
            SettingsEvent::LiveTabs(v) => settings::update(cx, |s| s.max_live_tabs = v),
            SettingsEvent::Blocking(on) => self.set_blocking(on, window, cx),
            SettingsEvent::StripTrackers(on) => shields::set_strips_tracking(cx, on),
            SettingsEvent::AskWhere(on) => {
                downloads::model(cx).update(cx, |m, cx| m.set_asks_where(on, cx))
            }
            SettingsEvent::ChooseDownloadFolder => self.choose_download_folder(window, cx),
            SettingsEvent::ResetDownloadFolder => {
                settings::update(cx, |s| s.download_folder = None)
            }
            SettingsEvent::List { name, on } => settings::update(cx, |s| {
                s.lists_off.retain(|off| *off != name);
                if !on {
                    s.lists_off.push(name);
                }
            }),
            SettingsEvent::ClearData => self.open_internal(InternalPage::ClearData, window, cx),
            SettingsEvent::GraphicsAcceleration(on) => {
                settings::update(cx, |s| s.graphics_acceleration = Some(on))
            }
            SettingsEvent::CheckForUpdates(on) => {
                settings::update(cx, |s| s.check_for_updates = on);
                if on {
                    crate::update::check_if_due(cx);
                }
            }
            SettingsEvent::CheckNow => crate::update::check_now(cx),
            SettingsEvent::OpenCrashFolder => {
                if let Some(folder) = crate::crash::folder() {
                    let _ = std::fs::create_dir_all(&folder);
                    cx.open_with_system(&folder);
                }
            }
            SettingsEvent::MakeDefault => {
                if let Err(e) = inkr_engine::open_default_apps_settings() {
                    tracing::warn!(error = %e, "could not open the Windows settings");
                }
            }
        }
        self.refresh_settings_page(cx);
    }

    fn choose_download_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |_, cx| {
            if let Ok(Ok(Some(paths))) = chosen.await {
                if let Some(path) = paths.into_iter().next() {
                    let _ = cx.update(|_, cx| {
                        settings::update(cx, |s| {
                            s.download_folder = Some(path.display().to_string())
                        })
                    });
                }
            }
        })
        .detach();
    }
}
