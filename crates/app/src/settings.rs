//! The profile's settings (ADR-012): one model every window observes, kept in the database.

use gpui::{App, AppContext as _, Context, Entity, Global};
use inkr_core::Settings;
use inkr_storage::queries;

use crate::{data, profile};

const KV_KEY: &str = "settings";

pub struct Model {
    settings: Settings,
}

struct Handle(Entity<Model>);

impl Global for Handle {}

/// Reads the settings. Call once, after [`data::init`] and before anything that uses them.
pub fn init(cx: &mut App) {
    let saved = data::storage(cx)
        .call_blocking(|conn| queries::kv_get(conn, KV_KEY))
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "could not read the settings");
            None
        });
    let settings = saved.map_or_else(Settings::default, |json| Settings::from_json(&json));
    inkr_ui::theme::set_choice(settings.theme);
    let model = cx.new(|_| Model { settings });
    cx.set_global(Handle(model));
}

pub fn model(cx: &App) -> Entity<Model> {
    cx.global::<Handle>().0.clone()
}

pub fn get(cx: &App) -> Settings {
    cx.global::<Handle>().0.read(cx).settings.clone()
}

/// Changes the settings, saves them and tells the windows. A private run changes nothing.
pub fn update(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    if profile::is_private() {
        return;
    }
    model(cx).update(cx, |model: &mut Model, cx: &mut Context<Model>| {
        let before = model.settings.clone();
        change(&mut model.settings);
        if model.settings == before {
            return;
        }
        inkr_ui::theme::set_choice(model.settings.theme);
        let json = model.settings.to_json();
        tracing::info!(settings = %json, "settings changed");
        data::storage(cx).run(move |conn| queries::kv_set(conn, KV_KEY, &json));
        cx.notify();
    });
}
