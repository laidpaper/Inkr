#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod browser_window;
mod keymap;
#[cfg(debug_assertions)]
mod test_hook;

use gpui::{
    px, size, App, AppContext as _, Application, Bounds, TitlebarOptions, WindowBounds,
    WindowOptions,
};

use browser_window::BrowserWindow;
use gpui_component::Root;

/// Debug builds log to the console; release builds (no console) log to a daily rolling file in
/// `%LOCALAPPDATA%\VBrowser\logs`. The returned guard must live for the whole of `main`.
fn init_logging() -> Option<tracing_appender::non_blocking::WorkerGuard> {
    // The binary crate is named `vbrowser`, so that is the log target prefix for app code.
    let filter = || {
        tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| "info,vbrowser_engine=debug,vbrowser=debug".into())
    };

    if cfg!(debug_assertions) {
        tracing_subscriber::fmt().with_env_filter(filter()).init();
        return None;
    }

    let dir = dirs::data_local_dir()?.join("VBrowser").join("logs");
    std::fs::create_dir_all(&dir).ok()?;
    let (writer, guard) =
        tracing_appender::non_blocking(tracing_appender::rolling::daily(dir, "vbrowser.log"));
    tracing_subscriber::fmt()
        .with_env_filter(filter())
        .with_writer(writer)
        .with_ansi(false)
        .init();
    Some(guard)
}

fn main() {
    // GPUI renders into a DirectComposition visual by default, which paints over child HWNDs, so
    // the WebView2 page would be invisible. Turn it off before `Application::new()` reads the
    // variable (see plan/notes/P0-findings.md). Done first thing, while still single-threaded.
    if std::env::var_os("GPUI_DISABLE_DIRECT_COMPOSITION").is_none() {
        std::env::set_var("GPUI_DISABLE_DIRECT_COMPOSITION", "1");
    }

    let _log_guard = init_logging();
    tracing::info!("V-Browser starting");

    Application::new()
        .with_assets(vbrowser_ui::icons::Assets)
        .run(|cx: &mut App| {
            gpui_component::init(cx);
            vbrowser_ui::fonts::load(cx);
            vbrowser_ui::theme::init(cx);
            vbrowser_ui::find_bar::init(cx);
            keymap::bind(cx);
            #[cfg(debug_assertions)]
            test_hook::start(cx);

            let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
            let result = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    // The tab strip is the title bar (ADR-005): no native caption.
                    titlebar: Some(TitlebarOptions {
                        title: Some("V-Browser".into()),
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    window_min_size: Some(size(px(480.), px(320.))),
                    ..Default::default()
                },
                |window, cx| {
                    let view = cx.new(|cx| BrowserWindow::new(window, cx));
                    // gpui-component widgets (the omnibox `Input`) require its `Root` as the
                    // window's first layer.
                    cx.new(|cx| Root::new(view, window, cx))
                },
            );
            if let Err(e) = result {
                tracing::error!(error = %e, "failed to open main window");
                cx.quit();
                return;
            }
            cx.activate(true);
        });
}
