//! WebView2 backend. The only place in the workspace that uses `windows` / `webview2_com`.

pub mod auth;
mod blocking;
pub mod certificates;
mod clear_data;
mod context_menu;
pub mod crash_dump;
pub mod downloads;
mod extensions;
mod find;
pub mod graphics;
mod handlers;
pub mod host;
pub mod instance;
mod modules;
pub mod page;
pub mod permissions;
pub mod popup;
pub mod runtime;
pub mod shell;
mod site_data;
mod util;
