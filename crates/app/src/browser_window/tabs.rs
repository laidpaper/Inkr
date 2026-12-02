//! The tab strip's side of the window: what it shows, what it reports, and the tab menu.

use std::rc::Rc;

use gpui::{
    point, px, App, AppContext as _, Bounds, Context, Entity, Pixels, Point, Window, WindowBounds,
    WindowKind, WindowOptions,
};
use inkr_core::{TabId, TabLifecycle};
use inkr_engine::PageView as _;
use inkr_ui::{
    context_menu::{Choose, ContextMenu, MenuItem},
    tab_layout,
    tab_strip::{tabs_available, TabItem, TabStrip, TabStripCallbacks},
};

use super::{tab_title, BrowserWindow};

/// An entry of the tab menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TabCommand {
    Reload,
    Duplicate,
    Pin(bool),
    Mute(bool),
    Close,
    CloseOthers,
    CloseRight,
    Reopen,
}

impl BrowserWindow {
    pub(super) fn tab_strip(&mut self, window: &Window, cx: &mut Context<Self>) -> TabStrip {
        let items = self
            .state
            .tabs
            .iter()
            .map(|tab| TabItem {
                id: tab.id,
                title: tab_title(tab).into(),
                active: self.state.active == Some(tab.id),
                loading: tab.loading,
                crashed: tab.crashed,
                pinned: tab.pinned,
                audible: tab.audible,
                muted: tab.muted,
                dimmed: tab.lifecycle != TabLifecycle::Live,
                favicon: self.favicons.get(&tab.id).cloned(),
            })
            .collect();

        // Keep the active tab in view when it, or the number of tabs, changes; otherwise leave
        // the scrolling to the user.
        let shown = self
            .state
            .active
            .and_then(|id| self.state.index_of(id))
            .map(|index| (index, self.state.tabs.len()));
        if shown != self.scrolled_to {
            if let Some((index, _)) = shown {
                let pinned: Vec<bool> = self.state.tabs.iter().map(|t| t.pinned).collect();
                let available = tabs_available(window.viewport_size().width.into());
                let layout = tab_layout::layout(&pinned, available);
                let left = -f32::from(self.tab_scroll.offset().x);
                let wanted = layout.reveal(index, left, available);
                self.tab_scroll.set_offset(point(px(-wanted), px(0.)));
            }
            self.scrolled_to = shown;
        }

        let callbacks = tab_callbacks(cx.entity());
        TabStrip::new(items, self.hovered_tab, self.tab_scroll.clone(), callbacks)
    }

    fn hover_tab(&mut self, id: TabId, inside: bool, cx: &mut Context<Self>) {
        let hovered = match (inside, self.hovered_tab) {
            (true, _) => Some(id),
            // Leaving one tab may be reported after entering the next.
            (false, Some(current)) if current == id => None,
            (false, current) => current,
        };
        if hovered != self.hovered_tab {
            self.hovered_tab = hovered;
            cx.notify();
        }
    }

    /// A tab is being dragged to `index`. The dragged tab becomes the active one.
    fn drag_tab(&mut self, id: TabId, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.move_tab(id, index) {
            self.activate_tab(id, window, cx);
            cx.notify();
        }
    }

    fn toggle_mute(&mut self, id: TabId, cx: &mut Context<Self>) {
        if let Some(muted) = self.state.tab(id).map(|t| !t.muted) {
            self.set_muted(id, muted, cx);
        }
    }

    fn set_muted(&mut self, id: TabId, muted: bool, cx: &mut Context<Self>) {
        if let Some(tab) = self.state.tab_mut(id) {
            tab.muted = muted;
        }
        if let Some(page) = self.pages.get(&id) {
            page.set_muted(muted);
        }
        cx.notify();
    }

    /// The menu for `id`: labels and what they do, in order.
    fn tab_menu_entries(&self, id: TabId) -> Vec<(MenuItem, TabCommand)> {
        let Some(tab) = self.state.tab(id) else {
            return Vec::new();
        };
        let entry = |label: &'static str, command, enabled, separator_before| {
            let item = MenuItem {
                label: label.into(),
                enabled,
                separator_before,
            };
            (item, command)
        };
        let (pin, mute) = (
            if tab.pinned { "Unpin tab" } else { "Pin tab" },
            if tab.muted { "Unmute tab" } else { "Mute tab" },
        );
        let others = !self.state.others_of(id).is_empty();
        let right = !self.state.right_of(id).is_empty();
        let closed = !self.state.closed_stack.is_empty();
        vec![
            entry("Reload", TabCommand::Reload, true, false),
            entry("Duplicate", TabCommand::Duplicate, true, false),
            entry(pin, TabCommand::Pin(!tab.pinned), true, false),
            entry(mute, TabCommand::Mute(!tab.muted), true, false),
            entry("Close tab", TabCommand::Close, true, true),
            entry("Close other tabs", TabCommand::CloseOthers, others, false),
            entry(
                "Close tabs to the right",
                TabCommand::CloseRight,
                right,
                false,
            ),
            entry("Reopen closed tab", TabCommand::Reopen, closed, true),
        ]
    }

    fn run_tab_command(
        &mut self,
        command: TabCommand,
        id: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The tab may have gone (`window.close()`) while the menu was open.
        if self.state.tab(id).is_none() {
            return;
        }
        tracing::debug!(?id, ?command, "tab menu");
        match command {
            TabCommand::Reload => {
                if let Some(page) = self.pages.get(&id) {
                    page.reload();
                }
            }
            TabCommand::Duplicate => {
                self.state.duplicate(id);
                self.after_tab_change(window, cx);
            }
            TabCommand::Pin(pinned) => {
                self.state.set_pinned(id, pinned);
                cx.notify();
            }
            TabCommand::Mute(muted) => self.set_muted(id, muted, cx),
            TabCommand::Close => self.close_tab(id, window, cx),
            TabCommand::CloseOthers => {
                let others = self.state.others_of(id);
                self.state.close_many(&others, id);
                self.after_tab_change(window, cx);
            }
            TabCommand::CloseRight => {
                let right = self.state.right_of(id);
                self.state.close_many(&right, id);
                self.after_tab_change(window, cx);
            }
            TabCommand::Reopen => self.switch_tab(window, cx, |s| s.reopen_closed()),
        }
        tracing::debug!(?command, tabs = self.state.tabs.len(), "tab menu done");
    }

    /// Opens the tab menu as its own window at `position` (in this window's coordinates), so that
    /// it can lie over the page (ADR-004).
    fn open_tab_menu(
        &mut self,
        id: TabId,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries = self.tab_menu_entries(id);
        if entries.is_empty() {
            return;
        }
        let (items, commands): (Vec<_>, Vec<_>) = entries.into_iter().unzip();
        let Some((left, top)) = self.engine.as_ref().and_then(|e| e.client_origin()) else {
            return;
        };
        let Some(display) = window.display(cx) else {
            return;
        };

        // Screen position in GPUI's logical pixels, kept on the window's display.
        let scale = window.scale_factor();
        let size = ContextMenu::window_size(&items);
        let area = display.bounds();
        let keep_inside = |at: Pixels, start: Pixels, length: Pixels, menu: Pixels| {
            at.min(start + length - menu).max(start)
        };
        let origin = point(
            keep_inside(
                px(left as f32 / scale) + position.x,
                area.origin.x,
                area.size.width,
                size.width,
            ),
            keep_inside(
                px(top as f32 / scale) + position.y,
                area.origin.y,
                area.size.height,
                size.height,
            ),
        );

        let view = cx.entity().downgrade();
        let owner = window.window_handle();
        let choose: Choose = Rc::new(move |choice, _menu: &mut Window, cx: &mut App| {
            let command = choice.and_then(|index| commands.get(index).copied());
            let view = view.clone();
            // After the menu's window is gone.
            cx.defer(move |cx| {
                let result = owner.update(cx, |_, window, cx| {
                    window.activate_window();
                    if let Some(command) = command {
                        let updated = view
                            .update(cx, |this, cx| this.run_tab_command(command, id, window, cx));
                        if updated.is_err() {
                            tracing::debug!("tab menu: the window is gone");
                        }
                    }
                });
                if let Err(e) = result {
                    tracing::debug!(error = %e, "tab menu: the window is gone");
                }
            });
        });

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds { origin, size })),
            titlebar: None,
            kind: WindowKind::PopUp,
            is_movable: false,
            display_id: Some(display.id()),
            ..Default::default()
        };
        // Deferred: a window cannot be opened while this one is handling an event.
        cx.defer(move |cx| {
            let opened = cx.open_window(options, |window, cx| {
                cx.new(|cx| ContextMenu::new(items, choose, window, cx))
            });
            if let Err(e) = opened {
                tracing::warn!(error = %e, "could not open the tab menu");
            }
        });
    }
}

fn tab_callbacks(view: Entity<BrowserWindow>) -> TabStripCallbacks {
    macro_rules! callback {
        (|$this:ident, $window:ident, $cx:ident $(, $arg:ident)*| $body:expr) => {{
            let view = view.clone();
            Rc::new(move |$($arg,)* $window: &mut Window, cx: &mut App| {
                view.update(cx, |$this, $cx| $body)
            })
        }};
    }
    TabStripCallbacks {
        activate: callback!(|this, window, cx, id| this.activate_tab(id, window, cx)),
        close: callback!(|this, window, cx, id| this.close_tab(id, window, cx)),
        new_tab: callback!(|this, window, cx| this.new_tab(window, cx)),
        move_to: callback!(|this, window, cx, id, index| this.drag_tab(id, index, window, cx)),
        hover: callback!(|this, _window, cx, id, inside| this.hover_tab(id, inside, cx)),
        menu: callback!(|this, window, cx, id, at| this.open_tab_menu(id, at, window, cx)),
        toggle_mute: callback!(|this, _window, cx, id| this.toggle_mute(id, cx)),
    }
}

#[cfg(any(debug_assertions, feature = "test-hook"))]
impl BrowserWindow {
    /// For the scripts (`test_hook.rs`): a tab behind the active one, like a link opened from it.
    pub(crate) fn open_in_background(
        &mut self,
        url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(opener) = self.state.active else {
            return;
        };
        self.state.open_background(url, opener);
        self.reconcile_pages();
        self.sync_chrome(window, cx);
    }
}

#[cfg(any(debug_assertions, feature = "test-hook"))]
impl BrowserWindow {
    /// For the scripts: a tab with only an address, as session restore will make them (P5).
    pub(crate) fn restore_tab(&mut self, url: &str, cx: &mut Context<Self>) {
        self.state.open_discarded(url, url, None);
        cx.notify();
    }
}

#[cfg(any(debug_assertions, feature = "test-hook"))]
impl BrowserWindow {
    /// For the scripts: what this window and the database hold, as `dump …` lines in the log.
    pub(crate) fn dump_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tabs: Vec<String> = self
            .state
            .tabs
            .iter()
            .map(|t| format!("{}{}", t.url, if t.pinned { "*" } else { "" }))
            .collect();
        let active = self.state.active.and_then(|id| self.state.index_of(id));
        tracing::info!("dump tabs={tabs:?} active={active:?}");
        let reply = crate::data::storage(cx).call(|conn| {
            use inkr_storage::queries::*;
            Ok((
                history_list(conn, &Default::default(), 1000, 0)?,
                bookmark_all(conn)?,
                kv_get(conn, "session")?,
            ))
        });
        cx.spawn_in(window, async move |_this, _cx| match reply.await {
            Ok((history, bookmarks, session)) => tracing::info!(
                "dump history={} first={:?} bookmarks={} session_bytes={}",
                history.len(),
                history.first().map(|h| h.url.clone()),
                bookmarks.len(),
                session.map_or(0, |s| s.len())
            ),
            Err(e) => tracing::warn!(error = %e, "dump failed"),
        })
        .detach();
    }
}
