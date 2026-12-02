//! Background tabs give their memory back: suspended after a while, discarded after a long while
//! or when there are too many. The rules are `vbrowser_core::plan_lifecycle`; this applies them.

use std::time::{Duration, Instant};

use gpui::{Context, Window};
use vbrowser_core::{plan_lifecycle, Transition};
use vbrowser_engine::PageView as _;

use super::BrowserWindow;

/// How often the rules are looked at.
pub const DEFAULT_TICK: Duration = Duration::from_secs(10);

impl BrowserWindow {
    /// Starts the timer that applies the lifecycle rules for as long as the window lives.
    pub(super) fn start_lifecycle_timer(window: &mut Window, cx: &mut Context<Self>) {
        let tick = crate::lifecycle_tick();
        cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor().timer(tick).await;
            let alive = this
                .update_in(cx, |this, window, cx| this.run_lifecycle(window, cx))
                .is_ok();
            if !alive {
                break;
            }
        })
        .detach();
    }

    fn run_lifecycle(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let plan = plan_lifecycle(
            &self.state.tabs,
            self.state.active,
            Instant::now(),
            &self.lifecycle_policy,
        );
        if plan.is_empty() {
            return;
        }
        for (id, transition) in plan {
            match transition {
                Transition::Suspend => {
                    if let Some(page) = self.pages.get(&id) {
                        tracing::info!(?id, "lifecycle: suspend");
                        page.suspend();
                    }
                }
                Transition::Discard => {
                    tracing::info!(?id, "lifecycle: discard");
                    if let Some(page) = self.pages.remove(&id) {
                        page.close();
                    }
                    self.state.discard(id);
                    self.load_started.remove(&id);
                }
            }
        }
        cx.notify();
    }
}
