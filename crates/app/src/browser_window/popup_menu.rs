//! A menu in a window of its own (ADR-004): it overlaps the page, which GPUI cannot draw over.

use std::rc::Rc;

use gpui::{
    point, px, App, AppContext as _, Bounds, Context, Pixels, Point, Window, WindowBounds,
    WindowKind, WindowOptions,
};
use inkr_ui::context_menu::{Choose, ContextMenu, MenuItem};

use super::BrowserWindow;

impl BrowserWindow {
    /// Opens `items` as a menu at `position` (in this window's coordinates), kept on its display.
    /// `run` gets the index of the item that was chosen, back in this window; nothing runs if the
    /// menu was dismissed.
    pub(super) fn open_popup_menu(
        &mut self,
        position: Point<Pixels>,
        items: Vec<MenuItem>,
        window: &mut Window,
        cx: &mut Context<Self>,
        run: impl Fn(&mut Self, usize, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if items.is_empty() {
            return;
        }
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
        let run = Rc::new(run);
        let choose: Choose = Rc::new(move |choice, _menu: &mut Window, cx: &mut App| {
            let (view, run) = (view.clone(), run.clone());
            // After the menu's window is gone.
            cx.defer(move |cx| {
                let result = owner.update(cx, |_, window, cx| {
                    window.activate_window();
                    if let Some(index) = choice {
                        let updated = view.update(cx, |this, cx| run(this, index, window, cx));
                        if updated.is_err() {
                            tracing::debug!("menu: the window is gone");
                        }
                    }
                });
                if let Err(e) = result {
                    tracing::debug!(error = %e, "menu: the window is gone");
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
                tracing::warn!(error = %e, "could not open a menu");
            }
        });
    }
}
