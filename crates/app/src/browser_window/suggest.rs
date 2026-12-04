//! Address bar suggestions: while the user types, the best matches from the history and the
//! bookmarks are listed under the address bar in a popup window (ADR-004) that never takes the
//! keyboard. Up/Down move the selection, Enter opens the selected row, Shift+Delete forgets it.
//!
//! The popup is a window of its own, so it is moved and sized by hand: never through GPUI's
//! `Window::resize`, which activates it on Windows and takes the keyboard from the address bar
//! (issue #1), and again whenever the browser window moves or changes size, so that it stays under
//! the address bar. It closes when the browser window goes to the background.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    point, px, size, AnyWindowHandle, App, AppContext as _, Bounds, Context, DisplayId, Entity,
    Pixels, Point, Size, Window, WindowBounds, WindowKind, WindowOptions,
};
use inkr_core::url_input::{is_address, resolve};
use inkr_storage::{queries, Suggestion, SuggestionKind};
use inkr_ui::suggestion_list::{
    move_selection, Choose, SuggestionList, SuggestionRow, TypedRow, MAX_ROWS, OVERLAP,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::BrowserWindow;
use crate::data;

/// The address bar may lose focus while the popup opens; a blur this soon after is not the user's.
const BLUR_GRACE: Duration = Duration::from_millis(500);

struct Popup {
    handle: AnyWindowHandle,
    list: Entity<SuggestionList>,
    /// The popup's own window, moved and sized with `inkr_engine::place_without_activating`.
    raw: Option<RawWindowHandle>,
    /// The display it was opened on: its size was worked out for that display's scale.
    display: DisplayId,
}

/// Where the popup goes for a number of rows.
struct Placement {
    /// In GPUI's logical pixels, for opening the window.
    origin: Point<Pixels>,
    size: Size<Pixels>,
    /// On the screen in physical pixels: x, y, width, height.
    screen: (i32, i32, i32, i32),
    display: DisplayId,
}

#[derive(Default)]
pub(super) struct Suggest {
    /// The text in the address bar the list is for.
    typed: String,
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
        let typed = text.clone();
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
                    Ok(rows) => this.show_suggestions(typed, rows, window, cx),
                    Err(e) => {
                        tracing::warn!(error = %e, "could not look up suggestions");
                        this.close_suggestions(cx);
                    }
                }
            });
        })
        .detach();
    }

    /// The first row of the list: what Enter does with the text as typed.
    fn typed_row(&self, cx: &App) -> TypedRow {
        let text = self.suggest.typed.trim().to_owned();
        let address = is_address(&text);
        let hint = if address {
            "Open address".to_owned()
        } else {
            format!(
                "Search with {}",
                crate::settings::get(cx).search_engine.name()
            )
        };
        TypedRow {
            text: text.into(),
            hint: hint.into(),
            address,
        }
    }

    fn show_suggestions(
        &mut self,
        typed: String,
        rows: Vec<Suggestion>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The user may have left the address bar while the database was answering.
        if !self.omnibox.read(cx).is_focused(window, cx) {
            self.close_suggestions(cx);
            return;
        }
        let shown = list_rows(&rows);
        self.suggest.typed = typed;
        let typed = self.typed_row(cx);
        self.suggest.rows = rows;
        self.suggest.selected = None;
        self.omnibox
            .update(cx, |o, cx| o.set_suggestions_open(true, cx));

        if let Some(popup) = &self.suggest.popup {
            popup
                .list
                .update(cx, |list, cx| list.set_rows(typed, shown, cx));
            self.place_suggestion_popup(window, cx);
        } else if !self.suggest.opening {
            self.open_suggestion_popup(typed, shown, window, cx);
        }
    }

    /// Where the popup goes for `rows` matches: continuing the address bar downwards (it starts
    /// `OVERLAP` up inside the bar), kept on the display.
    fn suggestion_placement(&self, rows: usize, window: &Window, cx: &App) -> Option<Placement> {
        let (left, top) = self.engine.as_ref().and_then(|e| e.client_origin())?;
        let display = window.display(cx)?;
        let omnibox = self.omnibox.read(cx).bounds();
        let scale = window.scale_factor();
        let area = display.bounds();
        let window_size = SuggestionList::window_size(rows, omnibox.size.width);
        let below = omnibox.origin.y + omnibox.size.height - px(OVERLAP);
        let origin = point(
            (px(left as f32 / scale) + omnibox.origin.x)
                .min(area.origin.x + area.size.width - window_size.width)
                .max(area.origin.x),
            (px(top as f32 / scale) + below)
                .min(area.origin.y + area.size.height - window_size.height)
                .max(area.origin.y),
        );
        let physical = |value: Pixels| (f32::from(value) * scale).round() as i32;
        Some(Placement {
            origin,
            size: window_size,
            screen: (
                left + physical(omnibox.origin.x),
                top + physical(below),
                physical(window_size.width),
                physical(window_size.height),
            ),
            display: display.id(),
        })
    }

    /// Puts the open popup under the address bar again, sized for its rows, without activating
    /// it. A popup whose browser window went to another display is closed instead: its contents
    /// were laid out for the old display's scale.
    fn place_suggestion_popup(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(popup) = &self.suggest.popup else {
            return;
        };
        let (raw, opened_on) = (popup.raw, popup.display);
        match self.suggestion_placement(self.suggest.rows.len(), window, cx) {
            Some(place) if place.display == opened_on => {
                if let Some(raw) = raw {
                    let (x, y, width, height) = place.screen;
                    inkr_engine::place_without_activating(raw, x, y, width, height);
                }
            }
            _ => self.close_suggestions(cx),
        }
    }

    /// The browser window moved or changed size: the popup follows the address bar. The address
    /// bar's own size is known only after the next frame is laid out, so it is placed again then.
    pub(super) fn suggestions_window_moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.suggest.popup.is_none() {
            return;
        }
        self.place_suggestion_popup(window, cx);
        cx.on_next_frame(window, |this, window, cx| {
            this.place_suggestion_popup(window, cx)
        });
    }

    /// The browser window became active or went to the background.
    pub(super) fn suggestions_activation_changed(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !window.is_window_active() {
            self.suggestions_blurred(window, cx);
        }
    }

    fn open_suggestion_popup(
        &mut self,
        typed: TypedRow,
        rows: Vec<SuggestionRow>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(place) = self.suggestion_placement(rows.len(), window, cx) else {
            return;
        };
        let (screen, display) = (place.screen, place.display);
        let owner_raw = HasWindowHandle::window_handle(window)
            .ok()
            .map(|h| h.as_raw());
        let owner = Window::window_handle(window);
        let view = cx.entity().downgrade();
        let choose: Choose = Rc::new(move |choice, _list: &mut Window, cx: &mut App| {
            let view = view.clone();
            cx.defer(move |cx| {
                let _ = owner.update(cx, |_, window, cx| {
                    let _ = view.update(cx, |this, cx| this.choose_suggestion(choice, window, cx));
                });
            });
        });
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: place.origin,
                size: size(place.size.width, place.size.height),
            })),
            titlebar: None,
            kind: WindowKind::PopUp,
            is_movable: false,
            // Created hidden and shown without activation below.
            show: false,
            focus: false,
            display_id: Some(display),
            ..Default::default()
        };
        self.suggest.opening = true;
        self.suggest.opened_at = Some(Instant::now());
        let view = cx.entity().downgrade();
        // Deferred: a window cannot be opened while this one is handling an event.
        cx.defer(move |cx| {
            let mut raw = None;
            let opened = cx.open_window(options, |popup_window, cx| {
                raw = HasWindowHandle::window_handle(popup_window)
                    .ok()
                    .map(|h| h.as_raw());
                // Shown without taking the keyboard from the address bar, which stays active.
                if let (Some(owner_raw), Ok(handle)) =
                    (owner_raw, HasWindowHandle::window_handle(popup_window))
                {
                    let (x, y, width, height) = screen;
                    // One panel with the address bar: rounded bottom corners on Windows 11.
                    inkr_engine::round_popup_corners(handle.as_raw());
                    inkr_engine::show_without_activating(
                        handle.as_raw(),
                        owner_raw,
                        x,
                        y,
                        width,
                        height,
                    );
                }
                cx.new(|cx| SuggestionList::new(typed, rows, choose, popup_window, cx))
            });
            let _ = view.update(cx, |this, cx| {
                this.suggest.opening = false;
                match opened {
                    Ok(handle) => {
                        let list = handle.entity(cx).ok();
                        // The text may have been cleared in the meantime.
                        match (list, this.suggest.typed.trim().is_empty()) {
                            (Some(list), false) => {
                                this.suggest.popup = Some(Popup {
                                    handle: handle.into(),
                                    list,
                                    raw,
                                    display,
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
            // More may have been typed while it opened: size it for the rows there are now.
            let _ = owner.update(cx, |_, window, cx| {
                let _ = view.update(cx, |this, cx| this.place_suggestion_popup(window, cx));
            });
        });
    }

    /// Closes the list. Safe to call when it is not open.
    pub(super) fn close_suggestions(&mut self, cx: &mut Context<Self>) {
        self.suggest.request += 1;
        self.suggest.typed.clear();
        self.suggest.rows.clear();
        self.suggest.selected = None;
        self.omnibox
            .update(cx, |o, cx| o.set_suggestions_open(false, cx));
        if let Some(popup) = self.suggest.popup.take() {
            let _ = popup.handle.update(cx, |_, w, _| w.remove_window());
        }
    }

    /// The address bar lost focus, or the browser window went to the background.
    pub(super) fn suggestions_blurred(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let left = |this: &Self, window: &Window, cx: &App| {
            !window.is_window_active() || !this.omnibox.read(cx).is_focused(window, cx)
        };
        let since_open = self.suggest.opened_at.map(|at| at.elapsed());
        match since_open {
            // Opening the popup may blur the address bar for a moment. Look again once that has
            // passed, so that a list whose window really lost the keyboard is never left behind.
            Some(elapsed) if elapsed < BLUR_GRACE => {
                let wait = BLUR_GRACE - elapsed;
                cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(wait).await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        if left(this, window, cx) {
                            this.close_suggestions(cx);
                        }
                    });
                })
                .detach();
            }
            _ => self.close_suggestions(cx),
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
    pub(super) fn remove_selected_suggestion(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        // The row for the text as typed stays, even with no matches left.
        self.suggest.selected = None;
        let shown = list_rows(&self.suggest.rows);
        let typed = self.typed_row(cx);
        if let Some(popup) = &self.suggest.popup {
            popup
                .list
                .update(cx, |list, cx| list.set_rows(typed, shown, cx));
        }
        self.place_suggestion_popup(window, cx);
    }

    /// A click on match `index`, or with `None` on the row of the text as typed.
    fn choose_suggestion(
        &mut self,
        choice: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let url = match choice {
            Some(index) => self.suggest.rows.get(index).map(|s| s.url.clone()),
            None => Some(resolve(
                &self.suggest.typed,
                crate::settings::get(cx).search_engine.template(),
            )),
        };
        let Some(url) = url.filter(|url| !url.is_empty()) else {
            return;
        };
        self.close_suggestions(cx);
        self.navigate_active(url, window, cx);
        window.focus(&self.focus_handle);
    }
}
