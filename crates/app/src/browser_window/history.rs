//! History: recording visits, and the history page that shows them.

use gpui::{Context, Window};
use inkr_core::{day_start_ms, local_day, url_input::is_recordable, TabId};
use inkr_storage::{queries, HistoryFilter};
use inkr_ui::history_page::{ClearRange, HistoryPageEvent, HistoryRow};

use super::BrowserWindow;
use crate::{data, profile};

/// How many entries the page lists at most.
const PAGE_LIMIT: usize = 500;

impl BrowserWindow {
    /// A page finished loading: it is now part of the history.
    pub(super) fn record_visit(&mut self, tab: TabId, cx: &mut Context<Self>) {
        if profile::is_private() {
            return;
        }
        let Some(tab) = self.state.tab(tab) else {
            return;
        };
        if !is_recordable(&tab.url) {
            return;
        }
        let (url, title) = (tab.url.clone(), tab.title.clone());
        let at = data::now_ms();
        data::storage(cx).run(move |conn| {
            queries::record_visit(conn, &url, Some(&title), at, "link").map(|_| ())
        });
    }

    /// The title of a page that is in the history changed (it often arrives after the load).
    pub(super) fn record_title(&mut self, tab: TabId, title: &str, cx: &mut Context<Self>) {
        if profile::is_private() {
            return;
        }
        let Some(tab) = self.state.tab(tab) else {
            return;
        };
        if title.is_empty() || !is_recordable(&tab.url) {
            return;
        }
        let (url, title) = (tab.url.clone(), title.to_owned());
        data::storage(cx).run(move |conn| queries::set_title(conn, &url, &title).map(|_| ()));
    }

    /// Reloads the list from the database for the current search.
    pub(super) fn refresh_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.history_query.clone();
        let text = (!query.trim().is_empty()).then(|| query.clone());
        let reply = data::storage(cx).call(move |conn| {
            let filter = HistoryFilter {
                text,
                ..Default::default()
            };
            queries::history_list(conn, &filter, PAGE_LIMIT, 0)
        });
        cx.spawn_in(window, async move |this, cx| {
            let entries = match reply.await {
                Ok(entries) => entries,
                Err(e) => {
                    tracing::warn!(error = %e, "could not read the history");
                    return;
                }
            };
            let rows: Vec<HistoryRow> = entries
                .into_iter()
                .map(|e| HistoryRow {
                    id: e.id,
                    url: e.url.into(),
                    title: e.title.into(),
                    last_visit: e.last_visit,
                })
                .collect();
            let loaded = rows.len();
            let _ = this.update_in(cx, |this, _window, cx| {
                // A newer search may have been typed while this one was read.
                if this.history_query != query {
                    return;
                }
                tracing::debug!(query = %this.history_query, rows = loaded, "history page loaded");
                this.history_page.update(cx, |page, cx| {
                    page.set_rows(&rows, data::local_offset_secs(), data::now_ms(), cx);
                });
            });
        })
        .detach();
    }

    pub(super) fn on_history_event(
        &mut self,
        _page: &gpui::Entity<inkr_ui::history_page::HistoryPage>,
        event: &HistoryPageEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let storage = data::storage(cx);
        match event {
            HistoryPageEvent::Search(text) => {
                self.history_query.clone_from(text);
                self.refresh_history(window, cx);
            }
            HistoryPageEvent::Open(url) => self.navigate_active(url.clone(), window, cx),
            HistoryPageEvent::Delete(id) => {
                let id = *id;
                storage.run(move |conn| queries::history_delete(conn, id).map(|_| ()));
                self.refresh_history(window, cx);
            }
            HistoryPageEvent::Clear(range) => {
                let (from, to) = clear_bounds(*range, data::now_ms(), data::local_offset_secs());
                storage.run(move |conn| queries::history_clear_range(conn, from, to).map(|_| ()));
                self.refresh_history(window, cx);
            }
        }
    }
}

/// The time range (unix ms, inclusive) a "Clear …" button forgets.
fn clear_bounds(range: ClearRange, now_ms: i64, offset_secs: i32) -> (i64, i64) {
    match range {
        ClearRange::LastHour => (now_ms - 3_600_000, i64::MAX),
        ClearRange::Today => (
            day_start_ms(local_day(now_ms, offset_secs), offset_secs),
            i64::MAX,
        ),
        ClearRange::All => (i64::MIN, i64::MAX),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkr_core::days_from_civil;

    #[test]
    fn what_each_clear_button_forgets() {
        let today = days_from_civil(2026, 12, 2);
        // 15:00 local at UTC+7 is 08:00 UTC.
        let now = (today * 86_400 + 8 * 3600) * 1000;
        let offset = 7 * 3600;
        assert_eq!(
            clear_bounds(ClearRange::LastHour, now, offset),
            (now - 3_600_000, i64::MAX)
        );
        // Today started at 00:00 local = 17:00 UTC the day before.
        assert_eq!(
            clear_bounds(ClearRange::Today, now, offset).0,
            (today * 86_400 - 7 * 3600) * 1000
        );
        assert_eq!(
            clear_bounds(ClearRange::All, now, offset),
            (i64::MIN, i64::MAX)
        );
    }
}
