//! Timing milestones for the performance budgets (plan/00-vision.md). Each is one `info` line,
//! `perf <name> ms=<milliseconds>`, which `scripts/perf-run.ps1` reads back.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
    time::{Duration, Instant},
};

static START: OnceLock<Instant> = OnceLock::new();
static FIRST_FRAME: AtomicBool = AtomicBool::new(false);
static FIRST_PAGE_LOAD: AtomicBool = AtomicBool::new(false);

/// Called first thing in `main`; everything is measured from here.
pub fn mark_start() {
    START.get_or_init(Instant::now);
}

fn since_start() -> Duration {
    START.get().map_or(Duration::ZERO, Instant::elapsed)
}

pub fn log(name: &str, elapsed: Duration) {
    tracing::info!("perf {name} ms={:.1}", elapsed.as_secs_f64() * 1000.0);
}

/// `main` until the first frame of the first window is drawn.
pub fn first_frame() {
    if !FIRST_FRAME.swap(true, Ordering::Relaxed) {
        log("startup", since_start());
    }
}

/// How long a page took from "navigation started" to "navigation completed". The first real page
/// of the run is logged as `first_page_load`, which is what the budget "first page painted" means
/// once the app is up; the rest as `page_load`.
pub fn page_load(elapsed: Duration) {
    let first = !FIRST_PAGE_LOAD.swap(true, Ordering::Relaxed);
    log(
        if first {
            "first_page_load"
        } else {
            "page_load"
        },
        elapsed,
    );
}
