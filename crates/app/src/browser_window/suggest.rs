//! Address bar suggestions: while the user types, the best matches from the history and the
//! bookmarks are listed under the address bar in a popup window (ADR-004) that never takes the
//! keyboard. Up/Down move the selection, Enter opens the selected row, Shift+Delete forgets it.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    point, px, size, AnyWindowHandle, App, AppContext as _, Bounds, Context, Entity, Window,
    WindowBounds, WindowKind, WindowOptions,
};
use inkr_storage::{queries, Suggestion, SuggestionKind};
use inkr_ui::suggestion_list::{move_selection, Choose, SuggestionList, SuggestionRow, MAX_ROWS};
use raw_window_handle::HasWindowHandle;

use super::BrowserWindow;
use crate::data;

/// The address bar may lose focus while the popup opens; a blur this soon after is not the user's.
const BLUR_GRACE: Duration = Duration::from_millis(500);

struct Popup {
    handle: AnyWindowHandle,
    list: Entity<SuggestionList>,
}

#[derive(Default)]
pub(super) struct Suggest {
    rows: Vec<Suggestion>,
    selected: Option<usize>,
    popup: Option<Popup>,
    /// A popup window is being opened (it is opened after the current event).
    opening: bool,
    /// When the popup was last asked for: opening a window deactivates this one for a moment,
    /// which is not the user leaving the address bar.
    opened_at: Option<Instant>,
    /// Counts requests, so that a slow answer to old text is dropped.
    request: u64,
}

fn list_rows(rows: &[Suggestion]) -> Vec<SuggestionRow> {
    rows.iter()
        .map(|s| SuggestionRow {
            title: s.title.clone().into(),
            url: s.url.clone().into(),
            bookmarked: s.kind == SuggestionKind::Bookmark,
        })
        .collect()
}

impl Suggest {
    /// For the scripts' dump.
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    pub(super) fn describe(&self) -> String {
        format!(
            "dump suggestions={:?} selected={:?} open={}",
            self.rows.iter().map(|s| s.url.as_str()).collect::<Vec<_>>(),
            self.selected,
            self.popup.is_some()
        )
    }
}

impl BrowserWindow {
    /// The text in the address bar was edited: look for matches.
    pub(super) fn suggestions_for(
        &mut self,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.suggest.request += 1;
        let request = self.suggest.request;
        if text.trim().is_empty() {
            self.close_suggestions(cx);
            return;
        }
        let now = data::now_ms();
        let reply =
            data::storage(cx).call(move |conn| queries::suggest(conn, &text, now, MAX_ROWS));
        cx.spawn_in(window, async move |this, cx| {
            let found = reply.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.suggest.request != request {
                    return;
                }
                match found {
                    Ok(rows) => this.show_suggestions(rows, window, cx),
                    Err(e) => {
                        tracing::warn!(error = %e, "could not look up suggestions");
                        this.close_suggestions(cx);
                    }
                }
            });
        })
        .detach();
    }

    fn show_suggestions(
        &mut self,
        rows: Vec<Suggestion>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The user may have left the address bar while the database was answering.
        if rows.is_empty() || !self.omnibox.read(cx).is_focused(window, cx) {
            self.close_suggestions(cx);
            return;
        }
        let shown = list_rows(&rows);
        self.suggest.rows = rows;
        self.suggest.selected = None;
        self.omnibox.update(cx, |o, _| o.set_suggestions_open(true));

        let bounds = self.omnibox.read(cx).bounds();
        let width = bounds.size.width;
        if let Some(popup) = &self.suggest.popup {
            let new_size = SuggestionList::window_size(shown.len(), width);
            popup.list.update(cx, |list, cx| list.set_rows(shown, cx));
            let _ = popup
                .handle
                .update(cx, |_, popup_window, _| popup_window.resize(new_size));
        } else if !self.suggest.opening {
            self.open_suggestion_popup(shown, bounds, window, cx);
        }
    }

    fn open_suggestion_popup(
        &mut self,
        rows: Vec<SuggestionRow>,
        omnibox: Bounds<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((left, top)) = self.engine.as_ref().and_then(|e| e.client_origin()) else {
            return;
        };
        let Some(display) = window.display(cx) else {
            return;
        };
        let scale = window.scale_factor();
        let area = display.bounds();
        let window_size = SuggestionList::window_size(rows.len(), omnibox.size.width);
        // Just under the address bar, kept on the display.
        let origin = point(
            (px(left as f32 / scale) + omnibox.origin.x)
                .min(area.origin.x + area.size.width - window_size.width)
                .max(area.origin.x),
            (px(top as f32 / scale) + omnibox.origin.y + omnibox.size.height + px(4.))
                .min(area.origin.y + area.size.height - window_size.height)
                .max(area.origin.y),
        );

        // Where the popup goes on the screen, in physical pixels (it is shown by hand below).
        let physical = |value: gpui::Pixels| (f32::from(value) * scale).round() as i32;
        let screen = (
            left + physical(omnibox.origin.x),
            top + physical(omnibox.origin.y + omnibox.size.height + px(4.)),
            physical(window_size.width),
            physical(window_size.height),
        );
        let owner_raw = HasWindowHandle::window_handle(window)
            .ok()
            .map(|h| h.as_raw());
        let owner = Window::window_handle(window);
        let view = cx.entity().downgrade();
        let choose: Choose = Rc::new(move |index, _list: &mut Window, cx: &mut App| {
            let view = view.clone();
            cx.defer(move |cx| {
                let _ = owner.update(cx, |_, window, cx| {
                    let _ = view.update(cx, |this, cx| this.choose_suggestion(index, window, cx));
                });
            });
        });
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin,
                size: size(window_size.width, window_size.height),
            })),
            titlebar: None,
            kind: WindowKind::PopUp,
            is_movable: false,
            // Created hidden and shown without activation below.
            show: false,
            focus: false,
            display_id: Some(display.id()),
            ..Default::default()
        };
        self.suggest.opening = true;
        self.suggest.opened_at = Some(Instant::now());
        let view = cx.entity().downgrade();
        // Deferred: a window cannot be opened while this one is handling an event.
        cx.defer(move |cx| {
            let opened = cx.open_window(options, |popup_window, cx| {
                // Shown without taking the keyboard from the address bar, which stays active.
                if let (Some(owner_raw), Ok(handle)) =
                    (owner_raw, HasWindowHandle::window_handle(popup_window))
                {
                    let (x, y, width, height) = screen;
                    inkr_engine::show_without_activating(
                        handle.as_raw(),
                        owner_raw,
                        x,
                        y,
                        width,
                        height,
                    );
                }
                cx.new(|cx| SuggestionList::new(rows, choose, popup_window, cx))
            });
            let _ = view.update(cx, |this, cx| {
                this.suggest.opening = false;
                match opened {
                    Ok(handle) => {
                        let list = handle.entity(cx).ok();
                        // The text may have been cleared in the meantime.
                        match (list, this.suggest.rows.is_empty()) {
                            (Some(list), false) => {
                                this.suggest.popup = Some(Popup {
                                    handle: handle.into(),
                                    list,
                                });
                            }
                            _ => {
                                let _ = handle.update(cx, |_, w, _| w.remove_window());
                            }
                        }
                    }
                    Err(e) => tracing::warn!(error = %e, "could not open the suggestions"),
                }
            });
        });
    }

    /// Closes the list. Safe to call when it is not open.
    pub(super) fn close_suggestions(&mut self, cx: &mut Context<Self>) {
        self.suggest.request += 1;
        self.suggest.rows.clear();
        self.suggest.selected = None;
        self.omnibox
            .update(cx, |o, _| o.set_suggestions_open(false));
        if let Some(popup) = self.suggest.popup.take() {
            let _ = popup.handle.update(cx, |_, w, _| w.remove_window());
        }
    }

    /// The address bar lost focus.
    pub(super) fn suggestions_blurred(&mut self, cx: &mut Context<Self>) {
        let recent = self
            .suggest
            .opened_at
            .is_some_and(|at| at.elapsed() < BLUR_GRACE);
        if !recent {
            self.close_suggestions(cx);
        }
    }

    /// Up (`-1`) or Down (`1`).
    pub(super) fn move_suggestion(&mut self, step: isize, cx: &mut Context<Self>) {
        let selected = move_selection(self.suggest.selected, self.suggest.rows.len(), step);
        self.suggest.selected = selected;
        if let Some(popup) = &self.suggest.popup {
            popup
                .list
                .update(cx, |list, cx| list.set_selected(selected, cx));
        }
    }

    /// The address of the selected row, if there is one.
    pub(super) fn selected_suggestion(&self) -> Option<String> {
        let row = self.suggest.rows.get(self.suggest.selected?)?;
        Some(row.url.clone())
    }

    /// Shift+Delete: forget the selected page. Bookmarks stay (they are removed with the star).
    pub(super) fn remove_selected_suggestion(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.suggest.selected else {
            return;
        };
        let Some(row) = self.suggest.rows.get(index) else {
            return;
        };
        if row.kind != SuggestionKind::History {
            return;
        }
        let url = self.suggest.rows.remove(index).url;
        data::storage(cx).run(move |conn| queries::history_delete_url(conn, &url).map(|_| ()));
        if self.suggest.rows.is_empty() {
            self.close_suggestions(cx);
            return;
        }
        self.suggest.selected = None;
        let shown = list_rows(&self.suggest.rows);
        let width = self.omnibox.read(cx).bounds().size.width;
        let new_size = SuggestionList::window_size(shown.len(), width);
        if let Some(popup) = &self.suggest.popup {
            popup.list.update(cx, |list, cx| list.set_rows(shown, cx));
            let _ = popup.handle.update(cx, |_, w, _| w.resize(new_size));
        }
    }

    /// A click on row `index`.
    fn choose_suggestion(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(url) = self.suggest.rows.get(index).map(|s| s.url.clone()) else {
            return;
        };
        self.close_suggestions(cx);
        self.navigate_active(url, window, cx);
        window.focus(&self.focus_handle);
    }
}
