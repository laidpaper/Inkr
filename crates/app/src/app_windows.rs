//! Browser windows: opening them, finding them, and quitting when the last one closes.

use gpui::{
    point, px, size, App, AppContext as _, Bounds, Pixels, TitlebarOptions, WindowBounds,
    WindowHandle, WindowOptions,
};
use gpui_component::Root;

use crate::browser_window::BrowserWindow;

/// How far a new window is offset from the one it was opened from.
const CASCADE: f32 = 32.0;

/// Opens a browser window with one new tab: at `bounds`, or centred.
pub fn open(cx: &mut App, bounds: Option<Bounds<Pixels>>) -> anyhow::Result<()> {
    let bounds = bounds.unwrap_or_else(|| Bounds::centered(None, size(px(1280.), px(800.)), cx));
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // The tab strip is the title bar (ADR-005): no native caption.
            titlebar: Some(TitlebarOptions {
                title: Some("Inkr".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_min_size: Some(size(px(480.), px(320.))),
            ..Default::default()
        },
        |window, cx| {
            let view = cx.new(|cx| BrowserWindow::new(window, cx));
            // gpui-component widgets (the omnibox `Input`) require its `Root` as the window's
            // first layer.
            cx.new(|cx| Root::new(view, window, cx))
        },
    )?;
    Ok(())
}

/// Where a window opened from one at `from` goes.
pub fn cascaded(from: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds {
        origin: from.origin + point(px(CASCADE), px(CASCADE)),
        size: from.size,
    }
}

/// The open browser windows, oldest first. (Popup menus are not among them.)
pub fn browser_windows(cx: &App) -> Vec<WindowHandle<Root>> {
    let mut windows: Vec<_> = cx
        .windows()
        .into_iter()
        .filter_map(|w| w.downcast::<Root>())
        .collect();
    windows.sort_by_key(|w| w.window_id().as_u64());
    windows
}

/// GPUI quits once no window at all is left; a lingering popup must not keep the app alive.
pub fn quit_when_last_closes(cx: &mut App) {
    cx.on_window_closed(|cx| {
        if browser_windows(cx).is_empty() {
            // What is queued for the database must reach the disk before the process ends.
            crate::data::flush(cx);
            cx.quit();
        }
    })
    .detach();
}
