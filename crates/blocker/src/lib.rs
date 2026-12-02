//! Ad and tracker blocking with Brave's `adblock` engine (ADR-007). A background thread loads the
//! cached engine, keeps the filter lists fresh and recompiles; until an engine exists nothing is
//! blocked.

mod lists;
mod matcher;
mod worker;

pub use lists::{default_sources, ListSource, Location};
pub use matcher::Matcher;
pub use worker::{Blocker, Config};
