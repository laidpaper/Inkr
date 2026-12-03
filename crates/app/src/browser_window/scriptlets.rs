//! Converting downloaded scriptlet modules (ADR-009): when the blocker has fetched a release's
//! modules, a page that is never shown loads them and reports their functions.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use gpui::{Context, Window};
use inkr_core::{EngineEvent, TabId};
use inkr_engine::PageView as _;

use super::BrowserWindow;
use crate::shields;

/// The id of the converting page. No tab ever has it.
pub(super) const CONVERTING_PAGE: TabId = TabId(u64::MAX - 1);

/// How often, and for how long after a window opens, it is checked whether modules have arrived.
const EVERY: Duration = Duration::from_secs(2);
const CHECKS: u32 = 90;
/// A conversion that has said nothing for this long is given up.
const PATIENCE: Duration = Duration::from_secs(30);

/// One conversion per process, successful or not: a failure is tried again at the next start.
static STARTED: AtomicBool = AtomicBool::new(false);

impl BrowserWindow {
    pub(super) fn start_scriptlet_watch(window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            for _ in 0..CHECKS {
                cx.background_executor().timer(EVERY).await;
                if STARTED.load(Ordering::Relaxed) {
                    return;
                }
                match this.update(cx, |this, cx| this.convert_scriptlets(cx)) {
                    Ok(false) => {}
                    Ok(true) => break,
                    Err(_) => return,
                }
            }
            cx.background_executor().timer(PATIENCE).await;
            let _ = this.update(cx, |this, _| {
                if this.converting.is_some() {
                    tracing::warn!("the scriptlet conversion did not answer");
                    this.stop_converting();
                }
            });
        })
        .detach();
    }

    /// Starts converting if modules are waiting. Returns whether it did.
    fn convert_scriptlets(&mut self, cx: &mut Context<Self>) -> bool {
        let (Some(folder), Some(engine)) = (shields::modules_to_convert(cx), &self.engine) else {
            return false;
        };
        if STARTED.swap(true, Ordering::Relaxed) {
            return false;
        }
        tracing::info!(tag = inkr_blocker::UBLOCK_TAG, "converting the scriptlets");
        let page = engine.create_utility_page(CONVERTING_PAGE);
        page.read_modules(&folder, inkr_blocker::SCRIPTLET_PAGE);
        self.converting = Some(page);
        true
    }

    pub(super) fn on_converting_event(&mut self, event: EngineEvent, cx: &mut Context<Self>) {
        let result = match event {
            EngineEvent::ModulesRead(result) => {
                result.and_then(|report| shields::save_converted(cx, &report))
            }
            EngineEvent::Failed(message) => Err(message),
            _ => return,
        };
        match result {
            Ok(count) => tracing::info!(count, "scriptlets converted"),
            Err(error) => tracing::warn!(%error, "the scriptlets could not be converted"),
        }
        self.stop_converting();
    }

    pub(super) fn stop_converting(&mut self) {
        if let Some(page) = self.converting.take() {
            page.close();
        }
    }
}
