#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browser_window;
mod popup;

use gpui::{
    px, size, App, AppContext as _, Application, Bounds, TitlebarOptions, WindowBounds,
    WindowOptions,
};

use browser_window::BrowserWindow;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,vbrowser_engine=debug,app=debug".into()),
        )
        .init();
    tracing::info!("V-Browser starting");

    Application::new().run(|cx: &mut App| {
        gpui_component::init(cx);

        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        let result = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("V-Browser".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(480.), px(320.))),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| BrowserWindow::new(window, cx)),
        );
        if let Err(e) = result {
            tracing::error!(error = %e, "failed to open main window");
            cx.quit();
            return;
        }
        cx.activate(true);
    });
}
