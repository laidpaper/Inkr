//! The zoom saved for each site (host): set with the zoom keys, applied whenever a tab goes to
//! that host. Small enough to keep in memory, so a navigation never waits for the database.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui::{App, Global};
use inkr_core::DEFAULT_ZOOM;
use inkr_storage::queries;

use crate::{data, profile};

struct Zooms(Rc<RefCell<HashMap<String, f64>>>);

impl Global for Zooms {}

/// Loads the saved zooms. Call once, after [`data::init`].
pub fn init(cx: &mut App) {
    let saved = data::storage(cx)
        .call_blocking(queries::site_zoom_all)
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "could not read the saved zoom levels");
            Vec::new()
        });
    cx.set_global(Zooms(Rc::new(RefCell::new(saved.into_iter().collect()))));
}

/// The zoom saved for `host`.
pub fn get(cx: &App, host: &str) -> Option<f64> {
    cx.global::<Zooms>().0.borrow().get(host).copied()
}

/// Saves `zoom` for `host`; the default zoom forgets it.
pub fn set(cx: &App, host: &str, zoom: f64) {
    let is_default = (zoom - DEFAULT_ZOOM).abs() < 1e-6;
    {
        let mut zooms = cx.global::<Zooms>().0.borrow_mut();
        if is_default {
            zooms.remove(host);
        } else {
            zooms.insert(host.to_owned(), zoom);
        }
    }
    // A private run forgets zoom levels when it ends.
    if profile::is_private() {
        return;
    }
    let host = host.to_owned();
    data::storage(cx)
        .run(move |conn| queries::set_site_zoom(conn, &host, (!is_default).then_some(zoom)));
}
