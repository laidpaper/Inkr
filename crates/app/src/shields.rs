//! Content filtering for the running app (ADR-007): the one blocker every window shares, plus the
//! profile's choices (blocking off altogether or for some sites, tracking-parameter stripping). All of it is kept in
//! memory, so a request never waits for the database.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    path::PathBuf,
    rc::Rc,
    sync::Arc,
};

use gpui::{App, Global};
use inkr_blocker::{Blocker, Config};
use inkr_core::{
    url_input::{host_of, strip_tracking_params},
    ExtensionRecords, PageFilter, ResourceKind,
};
use inkr_storage::queries;

use crate::{data, extensions, profile, settings};

const STRIP_KEY: &str = "strip_tracking_params";
/// Set to "1" when the user switched blocking off altogether.
const OFF_KEY: &str = "blocking_off";

pub struct Filter {
    blocker: Arc<Blocker>,
    /// Blocking as a whole.
    on: Cell<bool>,
    /// An enabled extension does the blocking, so ours stands aside (ADR-010).
    extension_blocks: Cell<bool>,
    /// Hosts blocking is switched off for.
    exempt: RefCell<HashSet<String>>,
    strip: Cell<bool>,
}

impl Filter {
    fn is_exempt(&self, page_url: &str) -> bool {
        !self.on.get()
            || self.extension_blocks.get()
            || host_of(page_url).is_some_and(|host| self.exempt.borrow().contains(&host))
    }
}

impl PageFilter for Filter {
    fn should_block(&self, url: &str, page_url: &str, kind: ResourceKind) -> bool {
        !self.is_exempt(page_url) && self.blocker.should_block(url, page_url, kind)
    }

    fn document_script(&self, page_url: &str) -> Option<String> {
        if self.is_exempt(page_url) {
            return None;
        }
        self.blocker.scriptlet_script(page_url)
    }

    fn cosmetic_script(&self, page_url: &str) -> Option<String> {
        if self.is_exempt(page_url) {
            return None;
        }
        self.blocker.cosmetic_script(page_url)
    }

    fn page_message(&self, page_url: &str, json: &str) -> Option<String> {
        if self.is_exempt(page_url) {
            return None;
        }
        self.blocker.answer(page_url, json)
    }

    fn rewrite_navigation(&self, url: &str) -> Option<String> {
        self.strip.get().then(|| strip_tracking_params(url))?
    }
}

struct Shields(Rc<Filter>);

impl Global for Shields {}

/// The filter lists of this run and where they are kept.
/// `off` names the lists the user switched off.
fn config(off: &[String]) -> Option<Config> {
    // Scripted runs never download anything: they bring their own list files, if any.
    #[cfg(any(debug_assertions, feature = "test-hook"))]
    if data::profile_overridden() {
        return Some(Config {
            dir: data::root()?.join("filters"),
            sources: crate::test_hook::filter_lists(),
            resources: crate::test_hook::scriptlet_resources()
                .or_else(|| data::root().map(|r| inkr_blocker::resources_path(&r.join("filters")))),
            download_scriptlets: crate::test_hook::wants_default_lists(),
        });
    }
    let dir = data::root()?.join("filters");
    let mut sources = inkr_blocker::default_sources();
    sources.retain(|s| !off.contains(&s.name));
    Some(Config {
        resources: Some(inkr_blocker::resources_path(&dir)),
        download_scriptlets: true,
        sources,
        dir,
    })
}

/// Starts loading the filters (which happens on its own thread) and reads the profile's choices.
/// Call once, after [`data::init`].
pub fn init(cx: &mut App) {
    let blocker = match config(&settings::get(cx).lists_off) {
        Some(config) => Blocker::start(config),
        None => Blocker::disabled(),
    };
    let (exempt, strip, off, added) = data::storage(cx)
        .call_blocking(|conn| {
            Ok((
                queries::adblock_disabled_hosts(conn)?,
                queries::kv_get(conn, STRIP_KEY)?,
                queries::kv_get(conn, OFF_KEY)?,
                queries::kv_get(conn, extensions::KV_KEY)?,
            ))
        })
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "could not read the blocking choices");
            Default::default()
        });
    // Extensions may not run in private browsing, so a private run keeps blocking itself.
    let extension_blocks = !profile::is_private()
        && added.is_some_and(|json| ExtensionRecords::from_json(&json).blocker_active());
    cx.set_global(Shields(Rc::new(Filter {
        extension_blocks: Cell::new(extension_blocks),
        blocker: Arc::new(blocker),
        on: Cell::new(off.as_deref() != Some("1")),
        exempt: RefCell::new(exempt.into_iter().collect()),
        strip: Cell::new(strip.as_deref() == Some("1")),
    })));
}

/// What the engine asks about each request.
pub fn filter(cx: &App) -> Rc<dyn PageFilter> {
    cx.global::<Shields>().0.clone()
}

/// Whether the filter lists are in use yet.
pub fn is_ready(cx: &App) -> bool {
    cx.global::<Shields>().0.blocker.is_ready()
}

/// The folder of downloaded scriptlet modules that waits to be converted.
pub fn modules_to_convert(cx: &App) -> Option<PathBuf> {
    cx.global::<Shields>().0.blocker.modules_to_convert()
}

/// Keeps and uses what the conversion reported.
pub fn save_converted(cx: &App, report: &str) -> Result<usize, String> {
    cx.global::<Shields>().0.blocker.save_converted(report)
}

/// Whether an extension is blocking instead of Inkr.
pub fn extension_blocks(cx: &App) -> bool {
    cx.global::<Shields>().0.extension_blocks.get()
}

pub fn set_extension_blocks(cx: &App, on: bool) {
    let on = on && !profile::is_private();
    if cx.global::<Shields>().0.extension_blocks.replace(on) != on {
        tracing::info!(on, "an extension does the blocking");
    }
}

/// Whether blocking is on at all.
pub fn is_on(cx: &App) -> bool {
    cx.global::<Shields>().0.on.get()
}

pub fn set_on(cx: &App, on: bool) {
    cx.global::<Shields>().0.on.set(on);
    tracing::info!(on, "content blocking changed altogether");
    if profile::is_private() {
        return;
    }
    data::storage(cx).run(move |conn| queries::kv_set(conn, OFF_KEY, if on { "0" } else { "1" }));
}

/// Whether blocking is on for `host` (when it is on at all).
pub fn enabled_for(cx: &App, host: &str) -> bool {
    !cx.global::<Shields>().0.exempt.borrow().contains(host)
}

pub fn set_enabled(cx: &App, host: &str, enabled: bool) {
    {
        let mut exempt = cx.global::<Shields>().0.exempt.borrow_mut();
        if enabled {
            exempt.remove(host);
        } else {
            exempt.insert(host.to_owned());
        }
    }
    tracing::info!(%host, enabled, "content blocking changed for a site");
    // A private run forgets the choice when it ends.
    if profile::is_private() {
        return;
    }
    let host = host.to_owned();
    data::storage(cx).run(move |conn| queries::set_adblock_enabled(conn, &host, enabled));
}

/// Whether tracking parameters are removed from addresses.
pub fn strips_tracking(cx: &App) -> bool {
    cx.global::<Shields>().0.strip.get()
}

pub fn set_strips_tracking(cx: &App, on: bool) {
    cx.global::<Shields>().0.strip.set(on);
    if profile::is_private() {
        return;
    }
    data::storage(cx).run(move |conn| queries::kv_set(conn, STRIP_KEY, if on { "1" } else { "0" }));
}
