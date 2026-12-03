//! The answers given to sites (ADR-011), kept in memory so a request is answered at once, and in
//! the database except in a private window.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui::{App, Global};
use inkr_core::PermissionKind;
use inkr_storage::queries;

use crate::{data, profile};

type Answers = HashMap<(String, PermissionKind), bool>;

struct Saved(Rc<RefCell<Answers>>);

impl Global for Saved {}

/// Loads the saved answers. Call once, after [`data::init`]. A private run starts with the
/// refusals only: what was allowed to the user's usual self is asked again.
pub fn init(cx: &mut App) {
    let private = profile::is_private();
    let saved = data::storage(cx)
        .call_blocking(queries::permission_all)
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "could not read the site permissions");
            Vec::new()
        });
    let answers = saved
        .into_iter()
        .filter(|(_, _, allowed)| !(private && *allowed))
        .filter_map(|(origin, kind, allowed)| {
            Some(((origin, PermissionKind::from_stored(&kind)?), allowed))
        })
        .collect();
    cx.set_global(Saved(Rc::new(RefCell::new(answers))));
}

/// The saved answer: `Some(true)` allowed, `Some(false)` blocked, `None` to be asked.
pub fn get(cx: &App, origin: &str, kind: PermissionKind) -> Option<bool> {
    cx.global::<Saved>()
        .0
        .borrow()
        .get(&(origin.to_owned(), kind))
        .copied()
}

/// Saves an answer; `None` forgets it.
pub fn set(cx: &App, origin: &str, kind: PermissionKind, allowed: Option<bool>) {
    {
        let mut answers = cx.global::<Saved>().0.borrow_mut();
        let key = (origin.to_owned(), kind);
        match allowed {
            Some(allowed) => answers.insert(key, allowed),
            None => answers.remove(&key),
        };
    }
    tracing::info!(%origin, kind = kind.as_str(), ?allowed, "site permission");
    if profile::is_private() {
        return;
    }
    let origin = origin.to_owned();
    data::storage(cx)
        .run(move |conn| queries::permission_set(conn, &origin, kind.as_str(), allowed));
}
