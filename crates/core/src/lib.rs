//! Pure domain model (no GPUI / Windows dependencies).

mod auth;
mod clear_data;
mod datefmt;
mod downloads;
mod events;
mod extension;
mod filtering;
mod fullscreen;
mod geometry;
mod graphics;
mod instance;
mod internal;
mod lifecycle;
mod logfile;
mod permissions;
mod profiles;
mod runtime;
mod session;
mod settings;
mod shortcuts;
mod state;
mod tab;
pub mod update;
pub mod url_input;
mod zoom;

pub use auth::auth_realm;
pub use clear_data::{ClearKinds, ClearPeriod, ClearRequest};
pub use datefmt::{
    civil_from_days, day_label, day_start_ms, days_from_civil, local_day, time_label,
};
pub use downloads::{
    format_bytes, free_path, utc_seconds, DownloadControl, DownloadEvent, DownloadId, DownloadItem,
    DownloadState,
};
pub use events::{EngineEvent, TabEvent};
pub use extension::{
    ExtensionEntry, ExtensionOp, ExtensionOutcome, ExtensionRecord, ExtensionRecords, Manifest,
    BUILT_IN_EXTENSIONS,
};
pub use filtering::{PageFilter, ResourceKind};
pub use fullscreen::Fullscreen;
pub use geometry::RectI32;
pub use graphics::{
    acceleration_by_default, GpuCrashWatch, CRASHES_TO_TURN_OFF, NO_ACCELERATION_ARGUMENTS,
};
pub use instance::{
    decode as decode_open, encode as encode_open, file_address, is_external_address, pipe_name,
};
pub use internal::{internal_page, is_internal_url, InternalPage, INTERNAL_SCHEME};
pub use lifecycle::{plan as plan_lifecycle, Policy as LifecyclePolicy, Transition};
pub use logfile::{LogFile, LOG_LIMIT};
pub use permissions::{origin_label, origin_of, PermissionKind, RequestId};
pub use profiles::{
    is_profile_id, LaunchOptions, ProfileInfo, Profiles, DEFAULT_PROFILE_ID, PROFILE_COLORS,
};
pub use runtime::{runtime_is_enough, MINIMUM_RUNTIME};
pub use session::{SessionSnapshot, TabSnapshot, WindowSnapshot};
pub use settings::{
    next_step, SearchEngine, Settings, StartupChoice, ThemeChoice, DISCARD_MINUTES, LIVE_TABS,
    SUSPEND_SECONDS,
};
pub use shortcuts::{KeyPress, ShortcutKey, BINDINGS as SHORTCUT_BINDINGS};
pub use state::{BrowserState, NEW_TAB_URL};
pub use tab::{ClosedTab, Tab, TabId, TabLifecycle};
pub use zoom::{zoom_in, zoom_out, zoom_percent, DEFAULT_ZOOM, ZOOM_STEPS};
