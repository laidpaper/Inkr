//! Clearing browsing data: our database here, the engine's cookies and caches through a page made
//! for the purpose (the page in front may be one of our own, with no engine behind it).

use gpui::{Context, Entity};
use inkr_core::{ClearKinds, ClearPeriod, ClearRequest, EngineEvent, TabId};
use inkr_engine::PageView as _;
use inkr_storage::queries;
use inkr_ui::clear_data_page::{ClearDataEvent, ClearDataPage, ClearStatus};

use super::BrowserWindow;
use crate::data;

/// The id of the page that does the engine's part. No tab ever has it.
pub(super) const CLEARING_PAGE: TabId = TabId(u64::MAX);

impl BrowserWindow {
    pub(super) fn on_clear_data_event(
        &mut self,
        _page: Entity<ClearDataPage>,
        event: &ClearDataEvent,
        cx: &mut Context<Self>,
    ) {
        let ClearDataEvent::Clear(period, kinds) = *event;
        self.clear_browsing_data(period, kinds, cx);
    }

    fn clear_browsing_data(
        &mut self,
        period: ClearPeriod,
        kinds: ClearKinds,
        cx: &mut Context<Self>,
    ) {
        let now = data::now_ms();
        let request = ClearRequest {
            kinds,
            from_ms: period.start_ms(now),
            to_ms: now,
        };
        tracing::info!(?period, ?kinds, "clearing browsing data");
        if kinds.downloads {
            let from = request.from_ms.unwrap_or(i64::MIN);
            crate::downloads::model(cx).update(cx, |m, cx| m.clear_since(from, cx));
        }
        if kinds.history {
            let from = request.from_ms.unwrap_or(i64::MIN);
            data::storage(cx)
                .run(move |conn| queries::history_clear_range(conn, from, i64::MAX).map(|_| ()));
            // Closed tabs are history too.
            self.state.forget_closed_tabs();
        }
        let Some(engine) = &self.engine else {
            self.clear_finished(Some("the web engine is not running".to_owned()), cx);
            return;
        };
        let page = engine.create_page(CLEARING_PAGE, None);
        page.clear_browsing_data(request);
        self.clearing = Some(page);
    }

    pub(super) fn on_clearing_event(&mut self, event: EngineEvent, cx: &mut Context<Self>) {
        match event {
            EngineEvent::BrowsingDataCleared { error } => self.clear_finished(error, cx),
            EngineEvent::Failed(message) => self.clear_finished(Some(message), cx),
            _ => {}
        }
    }

    fn clear_finished(&mut self, error: Option<String>, cx: &mut Context<Self>) {
        if let Some(page) = self.clearing.take() {
            page.close();
        }
        let status = match error {
            None => {
                tracing::info!("browsing data cleared");
                ClearStatus::Done
            }
            Some(message) => {
                tracing::warn!(%message, "browsing data was not cleared");
                ClearStatus::Failed(message.into())
            }
        };
        self.clear_data_page
            .update(cx, |page, cx| page.set_status(status, cx));
    }
}
