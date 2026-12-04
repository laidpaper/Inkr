//! Graphics acceleration of the engine (ADR-013, issue #4). Decided once when the process starts
//! and used by every window's engine: all of a profile's WebView2 processes must start with the
//! same switches, so a change in the settings applies at the next start.

use gpui::{App, AppContext as _, Entity, Global};
use inkr_core::{acceleration_by_default, GpuCrashWatch, NO_ACCELERATION_ARGUMENTS};

use crate::{data, settings};

pub struct Model {
    /// What this process's engines use.
    at_start: bool,
    crashes: GpuCrashWatch,
    /// Repeated GPU crashes turned acceleration off in this run: the windows say so.
    pub turned_off: bool,
}

struct Handle(Entity<Model>);

impl Global for Handle {}

/// Decides whether this process's engines use the graphics card. Call once, after
/// [`settings::init`] and before the first window. A profile that has not decided yet (a first
/// start, or the first start of a version that has the setting) decides from the graphics card
/// and saves it; after that the saved choice, the user's, is used.
pub fn init(cx: &mut App) {
    let at_start = match settings::get(cx).graphics_acceleration {
        Some(on) => on,
        None => {
            let adapters = inkr_engine::graphics_adapters();
            let on = acceleration_by_default(&adapters);
            tracing::info!(
                ?adapters,
                on,
                "graphics acceleration chosen for this machine"
            );
            settings::update(cx, |s| s.graphics_acceleration = Some(on));
            on
        }
    };
    tracing::info!(on = at_start, "graphics acceleration");
    let model = cx.new(|_| Model {
        at_start,
        crashes: GpuCrashWatch::default(),
        turned_off: false,
    });
    cx.set_global(Handle(model));
}

pub fn model(cx: &App) -> Entity<Model> {
    cx.global::<Handle>().0.clone()
}

/// Whether this process's engines draw with the graphics card.
pub fn at_start(cx: &App) -> bool {
    model(cx).read(cx).at_start
}

/// The engine's switches for this process, and the ones for the other setting (used when another
/// process of the profile already runs WebView2 with those). `extra` is what a scripted run adds.
pub fn browser_arguments(cx: &App, extra: &str) -> (String, String) {
    let with = |off: bool| {
        let parts = [if off { NO_ACCELERATION_ARGUMENTS } else { "" }, extra];
        parts
            .iter()
            .filter(|p| !p.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let off = !at_start(cx);
    (with(off), with(!off))
}

/// A page heard that the engine's GPU process exited. Enough of them close together turn
/// acceleration off for the next start, and the windows say so.
pub fn gpu_process_exited(cx: &mut App) {
    let now = data::now_ms().max(0) as u64;
    let turn_off = model(cx).update(cx, |m, _| m.crashes.record(now));
    if !turn_off || settings::get(cx).graphics_acceleration == Some(false) {
        return;
    }
    tracing::warn!("the GPU process keeps crashing: graphics acceleration off from the next start");
    settings::update(cx, |s| s.graphics_acceleration = Some(false));
    model(cx).update(cx, |m, cx| {
        m.turned_off = true;
        cx.notify();
    });
}

/// The notice was closed.
pub fn dismiss_notice(cx: &mut App) {
    model(cx).update(cx, |m, cx| {
        m.turned_off = false;
        cx.notify();
    });
}
