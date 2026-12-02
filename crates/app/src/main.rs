#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod app_windows;
mod browser_window;
mod keymap;
mod perf;
#[cfg(any(debug_assertions, feature = "test-hook"))]
mod test_hook;

use gpui::{App, Application};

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

    perf::mark_start();
    let _log_guard = init_logging();
    tracing::info!("V-Browser starting");

    Application::new()
        .with_assets(vbrowser_ui::icons::Assets)
        .run(|cx: &mut App| {
            perf::stage("platform_ready");
            gpui_component::init(cx);
            vbrowser_ui::fonts::load(cx);
            vbrowser_ui::theme::init(cx);
            vbrowser_ui::find_bar::init(cx);
            keymap::bind(cx);
            perf::stage("components_ready");
            app_windows::quit_when_last_closes(cx);
            #[cfg(any(debug_assertions, feature = "test-hook"))]
            test_hook::start(cx);

            if let Err(e) = app_windows::open(cx, None) {
                tracing::error!(error = %e, "failed to open main window");
                cx.quit();
                return;
            }
            perf::stage("window_opened");
            cx.activate(true);
        });
}

/// How the app treats background tabs. Settings will own this (P8); until then the defaults of
/// `LifecyclePolicy`, which scripted runs may shorten so they need not wait 15 minutes.
fn lifecycle_policy() -> vbrowser_core::LifecyclePolicy {
    #[allow(unused_mut)]
    let mut policy = vbrowser_core::LifecyclePolicy::default();
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    test_hook::override_policy(&mut policy);
    policy
}

fn lifecycle_tick() -> std::time::Duration {
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    if let Some(tick) = test_hook::lifecycle_tick() {
        return tick;
    }
    browser_window::DEFAULT_LIFECYCLE_TICK
}
