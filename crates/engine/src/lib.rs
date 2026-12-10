//! Web engine abstraction + WebView2 backend. All `unsafe` and COM usage lives in `webview2`.

mod error;
pub mod webview2;

pub use error::EngineError;
pub use inkr_core::{EngineEvent, TabEvent};
pub use webview2::{
    auth, certificates,
    crash_dump::{crash_for_test, install_crash_dumps},
    downloads,
    graphics::graphics_adapters,
    host::{EngineHost, EngineOptions},
    instance::{listen as listen_for_starts, send_to_running},
    page::PageHandle,
    permissions,
    popup::{place_without_activating, round_popup_corners, show_without_activating},
    runtime::runtime_version,
    shell::{open_default_apps_settings, open_runtime_download},
};

use std::path::Path;

use inkr_core::{ClearRequest, ExtensionOp, RectI32};

/// One live page (one per tab). Implemented by [`PageHandle`], which queues commands issued before
/// the page exists and replays them in order once it does.
pub trait PageView {
    fn navigate(&self, url: &str);
    fn go_back(&self);
    fn go_forward(&self);
    fn reload(&self);
    /// Reloads without using the cache.
    fn hard_reload(&self);
    fn stop(&self);
    /// Sets the zoom factor (`1.0` = 100%). It stays across navigations.
    fn set_zoom(&self, factor: f64);
    /// Searches the page for `term`, highlighting matches; results arrive as
    /// [`EngineEvent::FindResult`].
    fn find(&self, term: &str);
    /// Moves to the next or previous match of the running search.
    fn find_step(&self, forward: bool);
    /// Ends the search and removes the highlights.
    fn stop_find(&self);
    /// Opens the developer tools in their own window.
    fn open_dev_tools(&self);
    /// Forgets the profile's cookies, caches and so on; ends with
    /// [`EngineEvent::BrowsingDataCleared`].
    fn clear_browsing_data(&self, request: ClearRequest);
    /// Deletes the cookies and storage of one origin, then reloads the page.
    fn clear_site_data(&self, origin: &str);
    /// Lists, adds, switches or removes the profile's extensions; ends with
    /// [`EngineEvent::Extensions`].
    fn manage_extensions(&self, op: ExtensionOp);
    /// Loads `page` from `folder`, as a web origin of its own, and reports the one message its
    /// scripts post as [`EngineEvent::ModulesRead`].
    fn read_modules(&self, folder: &Path, page: &str);
    /// Shows the print preview.
    fn print(&self);
    /// Ends a page element's fullscreen, if there is one.
    fn exit_fullscreen(&self);
    /// Says again what address, title and history the page has, after the app showed another.
    fn report_page(&self);
    /// Whether Escape in the page is reported as [`EngineEvent::EscapePressed`] and kept from it.
    fn set_capture_escape(&self, capture: bool);
    fn set_muted(&self, muted: bool);
    /// Suspends a hidden page: scripts stop and memory is partly returned. Resumes by itself when
    /// the page is shown again.
    fn suspend(&self);
    /// Page rectangle in physical pixels, relative to the parent window's client area.
    fn set_bounds(&self, physical: RectI32);
    fn set_visible(&self, visible: bool);
    /// Gives keyboard focus to the page.
    fn focus(&self);
    /// Removes the page's handlers and closes its controller. Idempotent.
    fn close(&self);
}
