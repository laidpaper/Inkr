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

/// A named point on the way to the first frame, to see where startup goes.
pub fn stage(name: &str) {
    log(&format!("startup_{name}"), since_start());
}

/// Frame cost, summarised: how many frames, their mean and worst time, logged every two seconds
/// while frames keep coming. A frame is measured from the start of `render` to the paint of the
/// content area, the last element of the window, so it covers building, layout and painting the
/// tab strip and toolbar.
pub fn frame(elapsed: Duration) {
    use std::sync::Mutex;
    struct Stats {
        frames: u32,
        total: Duration,
        worst: Duration,
        since: Option<Instant>,
    }
    static STATS: Mutex<Stats> = Mutex::new(Stats {
        frames: 0,
        total: Duration::ZERO,
        worst: Duration::ZERO,
        since: None,
    });
    let Ok(mut stats) = STATS.lock() else {
        return;
    };
    let since = *stats.since.get_or_insert_with(Instant::now);
    stats.frames += 1;
    stats.total += elapsed;
    stats.worst = stats.worst.max(elapsed);
    if since.elapsed() >= Duration::from_secs(2) {
        tracing::info!(
            "perf frame_stats frames={} mean_ms={:.2} worst_ms={:.2}",
            stats.frames,
            stats.total.as_secs_f64() * 1000.0 / f64::from(stats.frames),
            stats.worst.as_secs_f64() * 1000.0
        );
        stats.frames = 0;
        stats.total = Duration::ZERO;
        stats.worst = Duration::ZERO;
        stats.since = Some(Instant::now());
    }
}
