//! Ad and tracker blocking with Brave's `adblock` engine (ADR-007). A background thread loads the
//! cached engine, keeps the filter lists fresh and recompiles; until an engine exists nothing is
//! blocked.

mod lists;
mod matcher;
mod preprocess;
mod scriptlets;
mod worker;

pub use lists::{default_sources, ListSource, Location};
pub use matcher::Matcher;
pub use scriptlets::{resources_path, PAGE as SCRIPTLET_PAGE, UBLOCK_TAG};
pub use worker::{Blocker, Config};
