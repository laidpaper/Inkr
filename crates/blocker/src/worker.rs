//! The blocker handle and the thread behind it.

use std::{
    path::PathBuf,
    sync::{
        mpsc::{self, RecvTimeoutError},
        Arc, PoisonError, RwLock,
    },
    time::{Duration, Instant, SystemTime},
};

use inkr_core::ResourceKind;

use crate::{
    lists::{self, ListSource, Location},
    matcher::Matcher,
    scriptlets,
};

/// How often a running browser looks whether the lists have become old.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);
/// How soon it tries again after a download failed.
const RETRY_AFTER: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone)]
pub struct Config {
    /// Where the lists and the cached engine are kept.
    pub dir: PathBuf,
    pub sources: Vec<ListSource>,
    /// The scripts scriptlet rules name ([`Matcher::use_resources`]), used if the file exists.
    pub resources: Option<PathBuf>,
    /// Whether uBlock's scriptlet modules are downloaded into `dir`.
    pub download_scriptlets: bool,
}

/// What the thread is told.
enum Message {
    /// The resources file changed.
    Reload,
}

type Shared = Arc<RwLock<Option<Arc<Matcher>>>>;

/// The compiled filters of the running browser. Dropping it ends its thread.
pub struct Blocker {
    current: Shared,
    /// Dropping it ends the thread.
    thread: Option<mpsc::Sender<Message>>,
    config: Option<Config>,
}

impl Blocker {
    /// A blocker that never blocks (no sources, or nowhere to keep them).
    pub fn disabled() -> Self {
        Self {
            current: Shared::default(),
            thread: None,
            config: None,
        }
    }

    /// Starts the background thread and returns at once.
    pub fn start(config: Config) -> Self {
        if config.sources.is_empty() {
            tracing::info!("no filter lists: nothing is blocked");
            return Self::disabled();
        }
        let current = Shared::default();
        let (sender, messages) = mpsc::channel();
        let shared = current.clone();
        let kept = config.clone();
        let spawned = std::thread::Builder::new()
            .name("inkr-blocker".into())
            .spawn(move || run(&config, &shared, &messages));
        if let Err(e) = spawned {
            tracing::error!(error = %e, "could not start the blocker thread");
        }
        Self {
            current,
            thread: Some(sender),
            config: Some(kept),
        }
    }

    fn matcher(&self) -> Option<Arc<Matcher>> {
        // A poisoned lock still holds a whole engine: it is only ever replaced.
        self.current
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn is_ready(&self) -> bool {
        self.matcher().is_some()
    }

    /// `false` until the filters are ready (fail-open).
    pub fn should_block(&self, url: &str, page_url: &str, kind: ResourceKind) -> bool {
        self.matcher()
            .is_some_and(|m| m.should_block(url, page_url, kind))
    }

    /// The folder of scriptlet modules the browser should convert, if one is waiting.
    pub fn modules_to_convert(&self) -> Option<PathBuf> {
        let config = self.config.as_ref().filter(|c| c.download_scriptlets)?;
        scriptlets::waiting_for_conversion(&config.dir)
    }

    /// Keeps what the conversion reported (`{"resources": [...]}`) and puts it to use.
    pub fn save_converted(&self, report: &str) -> Result<usize, String> {
        let config = self.config.as_ref().ok_or("no filters folder")?;
        let value: serde_json::Value = serde_json::from_str(report).map_err(|e| e.to_string())?;
        if let Some(error) = value.get("error") {
            return Err(error.to_string());
        }
        let resources = value.get("resources").ok_or("no resources reported")?;
        let json = resources.to_string();
        let count = Matcher::compile([]).use_resources(json.as_bytes());
        let count = count.map_err(|e| e.to_string())?;
        if count == 0 {
            return Err("no resources reported".to_owned());
        }
        lists::write_atomically(&scriptlets::resources_path(&config.dir), json.as_bytes())
            .map_err(|e| e.to_string())?;
        if let Some(thread) = &self.thread {
            let _ = thread.send(Message::Reload);
        }
        Ok(count)
    }

    /// See [`Matcher::scriptlet_script`].
    pub fn scriptlet_script(&self, page_url: &str) -> Option<String> {
        self.matcher()?.scriptlet_script(page_url)
    }

    /// See [`Matcher::cosmetic_script`].
    pub fn cosmetic_script(&self, page_url: &str) -> Option<String> {
        self.matcher()?.cosmetic_script(page_url)
    }

    /// See [`Matcher::answer`].
    pub fn answer(&self, page_url: &str, message: &str) -> Option<String> {
        self.matcher()?.answer(page_url, message)
    }
}

fn publish(config: &Config, shared: &Shared, mut matcher: Matcher) {
    if let Some(path) = config.resources.as_deref().filter(|p| p.is_file()) {
        match std::fs::read(path)
            .map_err(|e| e.to_string())
            .and_then(|json| matcher.use_resources(&json).map_err(|e| e.to_string()))
        {
            Ok(count) => tracing::info!(count, "scriptlet resources loaded"),
            Err(error) => tracing::warn!(%error, "scriptlet resources not loaded"),
        }
    }
    *shared.write().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(matcher));
}

/// Named after the lists in it, so that choosing others does not load the old engine.
fn cache_path(config: &Config) -> PathBuf {
    let names: Vec<&str> = config.sources.iter().map(|s| s.name.as_str()).collect();
    config.dir.join(format!("engine-{}.dat", names.join("+")))
}

fn run(config: &Config, shared: &Shared, messages: &mpsc::Receiver<Message>) {
    if let Err(e) = std::fs::create_dir_all(&config.dir) {
        tracing::warn!(error = %e, "could not create the filters folder");
    }
    load_cache(config, shared);
    loop {
        let wait = if refresh(config, shared, SystemTime::now()) {
            CHECK_EVERY
        } else {
            RETRY_AFTER
        };
        // Waits for the next check, serving what comes in meanwhile.
        let until = Instant::now() + wait;
        loop {
            match messages.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Message::Reload) => load_cache(config, shared),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

/// Publishes the cached engine, if there is a readable one.
fn load_cache(config: &Config, shared: &Shared) {
    let started = Instant::now();
    let Ok(data) = std::fs::read(cache_path(config)) else {
        return;
    };
    if let Some(matcher) = Matcher::deserialize(&data) {
        publish(config, shared, matcher);
        tracing::info!(
            "perf filters_cache_loaded ms={:.1} bytes={}",
            started.elapsed().as_secs_f64() * 1000.0,
            data.len()
        );
    }
}

/// Fetches stale lists and compiles if the engine in use is missing or older than a list. Returns
/// `false` if something should be tried again soon.
fn refresh(config: &Config, shared: &Shared, now: SystemTime) -> bool {
    let mut complete = true;
    if config.download_scriptlets {
        if let Err(error) = scriptlets::download(&config.dir) {
            tracing::warn!(%error, "scriptlet modules download failed");
            complete = false;
        }
    }
    for source in &config.sources {
        let Location::Url(url) = &source.location else {
            continue;
        };
        if !source.is_stale(&config.dir, now) {
            continue;
        }
        let started = Instant::now();
        match lists::download(url).and_then(|text| {
            lists::write_atomically(&source.path(&config.dir), text.as_bytes())
                .map_err(|e| e.to_string())
        }) {
            Ok(()) => tracing::info!(
                list = %source.name,
                ms = started.elapsed().as_millis(),
                "filter list downloaded"
            ),
            Err(error) => {
                tracing::warn!(list = %source.name, %error, "filter list download failed");
                complete = false;
            }
        }
    }

    let paths: Vec<PathBuf> = config.sources.iter().map(|s| s.path(&config.dir)).collect();
    let newest_list = paths.iter().filter_map(|p| lists::modified(p)).max();
    let cached = lists::modified(&cache_path(config));
    let have_engine = shared
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some();
    let outdated = match (newest_list, cached) {
        (None, _) => false,
        (Some(_), None) => true,
        (Some(list), Some(cache)) => list > cache || !have_engine,
    };
    if outdated {
        compile(config, shared, &paths);
    } else if !have_engine {
        tracing::info!("filters are not ready: nothing is blocked yet");
    }
    complete
}

fn compile(config: &Config, shared: &Shared, paths: &[PathBuf]) {
    let started = Instant::now();
    let texts: Vec<String> = paths
        .iter()
        .filter_map(|path| match std::fs::read_to_string(path) {
            Ok(text) => Some(text),
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "filter list not read");
                None
            }
        })
        .collect();
    if texts.is_empty() {
        return;
    }
    let matcher = Matcher::compile(texts.iter().map(String::as_str));
    let data = matcher.serialize();
    publish(config, shared, matcher);
    tracing::info!(
        "perf filters_compiled ms={:.1} lists={}",
        started.elapsed().as_secs_f64() * 1000.0,
        texts.len()
    );
    if let Err(e) = lists::write_atomically(&cache_path(config), &data) {
        tracing::warn!(error = %e, "could not cache the filter engine");
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A fresh directory under the system temp folder, removed at the end of the test.
    pub(crate) struct TempDir(pub PathBuf);

    impl TempDir {
        pub(crate) fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("inkr-blocker-test-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("temp dir");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const PAGE: &str = "https://example.test/";

    fn blocks(blocker: &Blocker) -> bool {
        blocker.should_block("https://ads.test/a.js", PAGE, ResourceKind::Script)
    }

    fn wait_until_ready(blocker: &Blocker) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !blocker.is_ready() {
            assert!(Instant::now() < deadline, "the blocker never became ready");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_local_list_is_compiled_cached_and_loaded_from_the_cache() {
        let dir = TempDir::new("cache");
        let list = dir.0.join("test.txt");
        std::fs::write(&list, "||ads.test^\nexample.test##.ad").expect("list");
        let config = Config {
            dir: dir.0.join("filters"),
            resources: None,
            download_scriptlets: false,
            sources: vec![ListSource {
                name: "test".into(),
                location: Location::File(list.clone()),
            }],
        };

        let first = Blocker::start(config.clone());
        wait_until_ready(&first);
        assert!(blocks(&first));
        assert!(first
            .cosmetic_script(PAGE)
            .is_some_and(|s| s.contains(".ad{display:none!important}")));
        drop(first);
        // The cache is written after the engine is published.
        let cache = cache_path(&config);
        let deadline = Instant::now() + Duration::from_secs(20);
        while !cache.is_file() {
            assert!(Instant::now() < deadline, "no cache");
            std::thread::sleep(Duration::from_millis(10));
        }

        // The cache alone is enough: the list is gone.
        std::fs::remove_file(&list).expect("remove");
        let shared = Shared::default();
        load_cache(&config, &shared);
        let second = Blocker {
            current: shared,
            thread: None,
            config: None,
        };
        assert!(blocks(&second));
    }

    #[test]
    fn nothing_is_blocked_without_filters() {
        let blocker = Blocker::disabled();
        assert!(!blocker.is_ready());
        assert!(!blocks(&blocker));
        assert_eq!(blocker.cosmetic_script(PAGE), None);

        let dir = TempDir::new("empty");
        let shared = Shared::default();
        let config = Config {
            dir: dir.0.clone(),
            resources: None,
            download_scriptlets: false,
            sources: vec![ListSource {
                name: "absent".into(),
                location: Location::File(dir.0.join("absent.txt")),
            }],
        };
        assert!(refresh(&config, &shared, SystemTime::now()));
        assert!(shared.read().expect("lock").is_none());
    }
}
