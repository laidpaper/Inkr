//! SQLite storage: history, bookmarks, per-site settings and a key-value table.
//!
//! Every query is a plain function over a `&Connection`, tested against an in-memory database.
//! [`Storage`] runs them on one dedicated background thread, so the UI never waits for the disk.

mod bookmarks;
mod db;
mod downloads;
mod error;
mod history;
mod kv;
mod permissions;
mod schema;
mod site_settings;
mod suggestions;

pub use bookmarks::{BookmarkKind, BookmarkNode};
pub use db::{Reply, Storage};
pub use downloads::DownloadRecord;
pub use error::{Result, StorageError};
pub use history::{HistoryEntry, HistoryFilter};
pub use rusqlite::Connection;
pub use suggestions::{frecency, Suggestion, SuggestionKind};

/// The queries, grouped by what they are about.
pub mod queries {
    pub use crate::bookmarks::*;
    pub use crate::downloads::*;
    pub use crate::history::*;
    pub use crate::kv::*;
    pub use crate::permissions::*;
    pub use crate::schema::{migrate, SCHEMA_VERSION};
    pub use crate::site_settings::*;
    pub use crate::suggestions::suggest;
}
