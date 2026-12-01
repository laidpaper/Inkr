//! Pure domain model (no GPUI / Windows dependencies).

mod events;
mod fullscreen;
mod geometry;
mod shortcuts;
mod state;
mod tab;
pub mod url_input;
mod zoom;

pub use events::{EngineEvent, TabEvent};
pub use fullscreen::Fullscreen;
pub use geometry::RectI32;
pub use shortcuts::{KeyPress, ShortcutKey, BINDINGS as SHORTCUT_BINDINGS};
pub use state::{BrowserState, NEW_TAB_URL};
pub use tab::{ClosedTab, Tab, TabId, TabLifecycle};
pub use zoom::{zoom_in, zoom_out, zoom_percent, DEFAULT_ZOOM, ZOOM_STEPS};
