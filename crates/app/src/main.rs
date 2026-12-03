#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod app_windows;
mod bookmarks;
mod browser_window;
mod data;
mod downloads;
mod extensions;
mod keymap;
mod perf;
mod permissions;
mod profile;
mod session;
mod shields;
mod site_zoom;
#[cfg(any(debug_assertions, feature = "test-hook"))]
mod test_hook;

use gpui::{App, Application};

/// Debug builds log to the console; release builds (no console) log to a daily rolling file in
/// `%LOCALAPPDATA%\Inkr\logs`. The returned guard must live for the whole of `main`.
fn init_logging() -> Option<tracing_appender::non_blocking::WorkerGuard> {
    // The binary crate is named `inkr`, so that is the log target prefix for app code.
    let filter = || {
        tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| "info,inkr_engine=debug,inkr=debug".into())
    };

    // A scripted release build (measurements) reads the log from the console, like a debug one.
    let scripted = cfg!(feature = "test-hook") && std::env::var_os("INKR_TEST_COMMANDS").is_some();
    if cfg!(debug_assertions) || scripted {
        tracing_subscriber::fmt().with_env_filter(filter()).init();
        return None;
    }

    let dir = dirs::data_local_dir()?.join("Inkr").join("logs");
    std::fs::create_dir_all(&dir).ok()?;
    let (writer, guard) =
        tracing_appender::non_blocking(tracing_appender::rolling::daily(dir, "inkr.log"));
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
    profile::set_options(inkr_core::LaunchOptions::from_args(
        std::env::args().skip(1),
    ));
    let _log_guard = init_logging();
    tracing::info!("Inkr starting");

    Application::new()
        .with_assets(inkr_ui::icons::Assets)
        .run(|cx: &mut App| {
            perf::stage("platform_ready");
            data::init(cx);
            profile::init(cx);
            downloads::init(cx);
            bookmarks::init(cx);
            session::init(cx);
            site_zoom::init(cx);
            permissions::init(cx);
            shields::init(cx);
            extensions::init(cx);
            gpui_component::init(cx);
            inkr_ui::fonts::load(cx);
            if profile::is_private() {
                inkr_ui::theme::use_private_palette();
            }
            inkr_ui::theme::init(cx);
            inkr_ui::find_bar::init(cx);
            keymap::bind(cx);
            perf::stage("components_ready");
            app_windows::quit_when_last_closes(cx);
            #[cfg(any(debug_assertions, feature = "test-hook"))]
            test_hook::start(cx);

            // Only the profile's first normal process brings its session back.
            let restores = profile::keeps_session(cx);
            let startup = if restores {
                session::Startup::AwaitSession
            } else {
                session::Startup::Blank
            };
            if let Err(e) = app_windows::open(cx, None, startup) {
                tracing::error!(error = %e, "failed to open main window");
                cx.quit();
                return;
            }
            perf::stage("window_opened");
            if restores {
                session::restore_on_startup(cx);
            }
            cx.activate(true);
        });
}

/// How the app treats background tabs. Settings will own this (P8); until then the defaults of
/// `LifecyclePolicy`, which scripted runs may shorten so they need not wait 15 minutes.
fn lifecycle_policy() -> inkr_core::LifecyclePolicy {
    #[allow(unused_mut)]
    let mut policy = inkr_core::LifecyclePolicy::default();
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
