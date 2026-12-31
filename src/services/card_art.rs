//! Card art fetch/cache service (HearthstoneJSON art crops).
//!
//! Provides frame-less square illustration crops for minion and hero
//! portraits, used by the upcoming opponent-board popup. Art comes from
//! HearthstoneJSON, the repo's trusted card-data provider:
//!
//! ```text
//! https://art.hearthstonejson.com/v1/256x/{cardId}.jpg
//! ```
//!
//! This is the "artcrop" URL verified live (HTTP 200, `image/jpeg` for
//! `CS2_041`) and matching hearthlinux's `bgtracker/data/art.py::ARTCROP_URL`
//! in the handoff materials. This crop style is what circular minion tiles
//! and hero orbs need and has the broadest CDN coverage (new sets and BG
//! tokens land here first).
//!
//! Offline-first: a failed fetch is negatively cached for a while so
//! repeated hovers don't retrigger requests; the UI renders a text-stat tile
//! in the meantime (later step). Not-found includes genuine CDN misses (new
//! / BG-token cardIds).
//!
//! Fetches run in spawned tokio tasks behind a small semaphore so callers
//! and the main loop never block; concurrent lookups of the same card
//! dedupe into a single download via a `tokio::sync::watch` fan-out,
//! mirroring the in-flight dedupe pattern in `api/client.rs`.
//!
//! Golden ids (`..._G`) have no art of their own; like hearthlinux, we fall
//! back to the base card's art (visually identical apart from animation).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::{Mutex, Semaphore, watch};

/// Base URL for art crops; occurrences of `{}` are replaced by the card id.
pub const CROP_URL_TEMPLATE: &str = "https://art.hearthstonejson.com/v1/256x/{}.jpg";
/// Full Battlegrounds card renders (normal: `<id>`, golden: `<golden id>_golden`).
pub const RENDER_URL_TEMPLATE: &str = "https://static.firestoneapp.com/cards/bgs/enUS/512/{}.png";
/// Full Constructed card renders (256px PNG) from HearthstoneJSON.
pub const CONSTRUCTED_RENDER_URL_TEMPLATE: &str =
    "https://art.hearthstonejson.com/v1/render/latest/enUS/256x/{}.png";
/// Row tiles, as deck trackers show them.
pub const TILE_URL_TEMPLATE: &str = "https://art.hearthstonejson.com/v1/tiles/{}.png";

/// How long a failed lookup suppresses retry attempts.
const NEGATIVE_TTL: Duration = Duration::from_secs(10 * 60);

/// Max simultaneous art downloads.
const MAX_CONCURRENT_FETCHES: usize = 4;

/// Errors surfaced by [`CardArtService::get`].
#[derive(Debug, Clone, thiserror::Error)]
pub enum ArtError {
    /// No art available (offline or not on the CDN); the UI should render a
    /// text-stat tile.
    #[error("no art available for {0}")]
    NotFound(String),
    /// Unexpected failure (e.g. unwritable cache dir).
    #[error("card art service error: {0}")]
    Io(String),
}

/// Shared mutable state: negative cache + in-flight lookups.
struct State {
    /// cardId -> time of last failed lookup; suppressed until now + TTL.
    negative: HashMap<String, Instant>,
    /// cardId -> completion watch of an in-flight fetch.
    in_flight: HashMap<String, watch::Receiver<Option<Result<PathBuf, ArtError>>>>,
}

/// Async card-art fetch + disk cache service (HearthstoneJSON art crops).
pub struct CardArtService {
    http: reqwest::Client,
    cache_dir: PathBuf,
    base_crop_url: String,
    permits: Arc<Semaphore>,
    state: Arc<Mutex<State>>,
}

impl CardArtService {
    /// Create a service rooted at the XDG cache dir
    /// (`.../battlegrounds-tracker/art`).
    pub fn new() -> Self {
        Self::with_cache_dir(xdg_art_cache_dir())
    }

    /// Create a service with an explicit cache root (tests, custom setup).
    pub fn with_cache_dir(cache_dir: PathBuf) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent("BattlegroundsTrackerLinux/0.2.3")
            .build()
            .expect("Failed to build HTTP client");
        Self {
            http,
            cache_dir,
            base_crop_url: CROP_URL_TEMPLATE.to_owned(),
            permits: Arc::new(Semaphore::new(MAX_CONCURRENT_FETCHES)),
            state: Arc::new(Mutex::new(State {
                negative: HashMap::new(),
                in_flight: HashMap::new(),
            })),
        }
    }

    /// Directory under which art files are cached (`<root>/art`).
    /// Deck-tracker style row tiles (256x59 PNG with a transparent left
    /// end), cached next to the portrait art.
    pub fn tiles() -> Self {
        let mut s = Self::with_cache_dir(xdg_art_cache_dir().with_file_name("tiles"));
        s.base_crop_url = TILE_URL_TEMPLATE.to_owned();
        s
    }

    /// Full Battlegrounds card renders (512 px wide), from Firestone's
    /// image server, which also has golden versions (`<golden id>_golden`).
    pub fn card_renders() -> Self {
        Self::localized_renders("renders", RENDER_URL_TEMPLATE)
    }

    /// Card images carry text, so each language has its own folder.
    fn localized_renders(folder: &str, template: &str) -> Self {
        let locale = crate::i18n::lang().card_locale();
        let folder = if locale == "enUS" { folder.to_owned() } else { format!("{folder}-{locale}") };
        let mut s = Self::with_cache_dir(xdg_art_cache_dir().with_file_name(folder));
        s.base_crop_url = template.replace("enUS", locale);
        s
    }

    /// Full Constructed card renders (256 px wide PNG) from HearthstoneJSON.
    pub fn constructed_renders() -> Self {
        Self::localized_renders("constructed-renders", CONSTRUCTED_RENDER_URL_TEMPLATE)
    }

    /// Clears cached full-card renders (BG + Constructed) when a new Hearthstone
    /// patch lands so reworked cards immediately fetch updated stats & text art.
    /// Leaves portrait crops (`art/`) and deck row strips (`tiles/`) untouched.
    pub fn clear_render_caches() -> usize {
        let base = xdg_art_cache_dir();
        let mut removed = 0usize;
        for name in ["renders", "constructed-renders", "renders-frFR", "constructed-renders-frFR"] {
            let dir = base.with_file_name(name);
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && std::fs::remove_file(&p).is_ok() {
                    removed += 1;
                }
            }
        }
        if removed > 0 {
            tracing::info!("Cleared {removed} cached card renders after Hearthstone patch update");
        }
        removed
    }

    pub fn cache_dir(&self) -> &PathBuf {
        &self.cache_dir
    }

    /// Cache file path for a card id.
    pub fn cache_path(&self, card_id: &str) -> PathBuf {
        self.cache_dir.join(format!("{}.jpg", sanitize(card_id)))
    }

    /// Crop-art URL for a card id (kept public for logging/tests).
    pub fn crop_url(&self, card_id: &str) -> String {
        self.base_crop_url.replace("{}", card_id)
    }

    /// Golden-suffix fallback id (`TEAM_006_G` -> `TEAM_006`), like
    /// hearthlinux: goldens have no art of their own but the base card's is
    /// identical.
    fn base_id(card_id: &str) -> Option<&str> {
        card_id.strip_suffix("_G")
    }

    /// Resolve art for `card_id` to a cached file path.
    ///
    /// Order: disk cache hit -> fresh negative cache (`NotFound`) -> join an
    /// in-flight fetch -> spawn a new fetch. Never blocks on a synchronous
    /// thread; waits are async and lock-free once registered.
    ///
    /// # Errors
    ///
    /// Returns [`ArtError::NotFound`] when the card has no art (offline or
    /// missing on the CDN) or the negative cache is still fresh, and
    /// [`ArtError::Io`] when the cache dir is unwritable.
    pub async fn get(&self, card_id: &str) -> Result<PathBuf, ArtError> {
        if card_id.is_empty() {
            return Err(ArtError::NotFound(card_id.to_owned()));
        }

        let cache_path = self.cache_path(card_id);
        if cache_path.is_file() {
            return Ok(cache_path);
        }

        let mut wait_rx = {
            let mut state = self.state.lock().await;

            if let Some(at) = state.negative.get(card_id) {
                if at.elapsed() < NEGATIVE_TTL {
                    return Err(ArtError::NotFound(card_id.to_owned()));
                }
                tracing::debug!("card art negative cache expired for {}", card_id);
                state.negative.remove(card_id);
            }

            if let Some(rx) = state.in_flight.get(card_id) {
                rx.clone()
            } else {
                let (tx, rx) = watch::channel(None);
                state.in_flight.insert(card_id.to_owned(), rx.clone());
                drop(state);
                self.spawn_fetch(card_id.to_owned(), tx);
                rx
            }
        };

        // Initial watch value is None; the fetch always resolves it.
        if wait_rx.changed().await.is_ok()
            && let Some(result) = wait_rx.borrow_and_update().as_ref()
        {
            return result.clone();
        }

        // Defensive: watch was dropped without resolving; surface as NotFound.
        Err(ArtError::NotFound(card_id.to_owned()))
    }

    /// Spawn the download task for one card; the task resolves the watch,
    /// updates the negative cache, and removes the in-flight entry.
    ///
    /// Uses a shared background tokio runtime (not `tokio::spawn` directly)
    /// so the popup can call [`get`](Self::get) from the GTK main loop,
    /// which runs *outside* any tokio reactor.
    fn spawn_fetch(&self, card_id: String, tx: watch::Sender<Option<Result<PathBuf, ArtError>>>) {
        let http = self.http.clone();
        let cache_dir = self.cache_dir.clone();
        let base_crop_url = self.base_crop_url.clone();
        let permits = self.permits.clone();
        let state = self.state.clone();

        shared_runtime().spawn(async move {
            let result =
                fetch_to_cache(&http, &cache_dir, &base_crop_url, &permits, &card_id).await;
            if let Err(ArtError::NotFound(_)) = &result {
                tracing::debug!("card art miss for {}", card_id);
            }
            let mut finished = state.lock().await;
            if let Err(ArtError::NotFound(_)) = &result {
                finished.negative.insert(card_id.clone(), Instant::now());
            }
            finished.in_flight.remove(&card_id);
            let _ = tx.send(Some(result));
        });
    }
}

impl Default for CardArtService {
    fn default() -> Self {
        Self::new()
    }
}

/// Shared multi-thread runtime for card-art fetches.
///
/// The UI thread (glib main loop) has no tokio reactor of its own; the
/// log-processing thread uses a current-thread runtime. This small shared
/// runtime lets any thread kick off HTTP fetches without blocking the UI.
fn shared_runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_io()
            .enable_time()
            .build()
            .expect("Failed to build card-art runtime")
    })
}

/// URL used in tests: fails instantly (nothing listens on port 1).
#[cfg(test)]
const OFFLINE_TEST_URL: &str = "http://127.0.0.1:1/v1/256x/{}.jpg";

/// Download card art (full id, then golden base-id fallback) into the cache.
async fn fetch_to_cache(
    http: &reqwest::Client,
    cache_dir: &Path,
    base_crop_url: &str,
    permits: &Semaphore,
    card_id: &str,
) -> Result<PathBuf, ArtError> {
    let _permit = permits
        .acquire()
        .await
        .map_err(|e| ArtError::Io(e.to_string()))?;

    let mut ids: Vec<&str> = vec![card_id];
    if let Some(base) = CardArtService::base_id(card_id) {
        ids.push(base);
    }

    // A card without an image in this language is shown in English.
    let mut urls: Vec<String> = ids.iter().map(|id| base_crop_url.replace("{}", id)).collect();
    if base_crop_url.contains("/frFR/") {
        let english = base_crop_url.replace("/frFR/", "/enUS/");
        urls.extend(ids.iter().map(|id| english.replace("{}", id)));
    }

    for url in urls {
        match fetch_bytes(http, &url).await {
            Ok(bytes) => {
                let dest = cache_dir.join(format!("{}.jpg", sanitize(card_id)));
                return match write_atomic(&dest, &bytes).await {
                    Ok(()) => Ok(dest),
                    Err(e) => Err(ArtError::Io(format!(
                        "failed to store {} art: {}",
                        card_id, e
                    ))),
                };
            }
            Err(e) => {
                tracing::debug!("no HearthstoneJSON art via {}: {}", url, e);
            }
        }
    }
    Err(ArtError::NotFound(card_id.to_owned()))
}

/// GET one URL; any failure maps to `NotFound` so callers fall back to the
/// text-stat tile (offline-first: we do not distinguish offline from miss).
async fn fetch_bytes(http: &reqwest::Client, url: &str) -> Result<Vec<u8>, ArtError> {
    let resp = http
        .get(url)
        .send()
        .await
        .map_err(|e| ArtError::NotFound(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(ArtError::NotFound(format!("HTTP {}", resp.status())));
    }
    resp.bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| ArtError::Io(e.to_string()))
}

/// Atomic cache write: temp file + rename.
async fn write_atomic(dest: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let parent = dest
        .parent()
        .ok_or_else(|| anyhow::anyhow!("art cache path has no parent"))?;
    tokio::fs::create_dir_all(parent).await?;
    let tmp = dest.with_extension("jpg.tmp");
    let mut f = tokio::fs::File::create(&tmp).await?;
    f.write_all(bytes).await?;
    f.flush().await?;
    drop(f);
    tokio::fs::rename(&tmp, dest).await?;
    Ok(())
}

/// Strip path-unsafe characters from a card id used as a filename.
fn sanitize(card_id: &str) -> String {
    card_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect()
}

/// Default art cache root under XDG cache (mirrors the cards.rs data-dir
/// pattern): `$XDG_CACHE_HOME/battlegrounds-tracker/art`.
pub fn xdg_art_cache_dir() -> PathBuf {
    directories::ProjectDirs::from("net", "hsreplay", "battlegrounds-tracker")
        .map(|dirs| dirs.cache_dir().join("art"))
        .unwrap_or_else(|| PathBuf::from(".art-cache"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offline_service(cache: PathBuf) -> CardArtService {
        let mut svc = CardArtService::with_cache_dir(cache);
        svc.base_crop_url = OFFLINE_TEST_URL.to_owned();
        svc
    }

    #[test]
    fn xdg_dir_ends_with_art() {
        let dir = xdg_art_cache_dir();
        assert!(
            dir.ends_with("art"),
            "expected .../art, got {}",
            dir.display()
        );
        assert!(dir.to_string_lossy().contains("battlegrounds-tracker"));
    }

    #[test]
    fn cache_path_is_keyed_by_card_id() {
        let svc = CardArtService::with_cache_dir(PathBuf::from("/tmp/x-test/art"));
        assert_eq!(
            svc.cache_path("CS2_041"),
            PathBuf::from("/tmp/x-test/art/CS2_041.jpg")
        );
        // Path-unsafe characters are stripped from filenames.
        assert_eq!(
            svc.cache_path("A/B C"),
            PathBuf::from("/tmp/x-test/art/ABC.jpg")
        );
    }

    #[test]
    fn url_construction_matches_verified_pattern() {
        let svc = CardArtService::with_cache_dir(PathBuf::from("/tmp/x-test"));
        assert_eq!(
            svc.crop_url("BG22_HERO_100"),
            "https://art.hearthstonejson.com/v1/256x/BG22_HERO_100.jpg"
        );
    }

    #[tokio::test]
    async fn offline_fetch_is_negatively_cached() {
        let dir = tempfile::tempdir().unwrap();
        let svc = offline_service(dir.path().to_path_buf());

        // First call: connection refused -> NotFound, negative-cached.
        let first = svc.get("GILA_800").await;
        assert!(matches!(first, Err(ArtError::NotFound(id)) if id == "GILA_800"));

        // Second call must hit the negative cache (retry suppressed).
        let second = svc.get("GILA_800").await;
        assert!(matches!(second, Err(ArtError::NotFound(_))));
    }

    #[tokio::test]
    async fn concurrent_deduped_lookups_resolve_consistently() {
        let dir = tempfile::tempdir().unwrap();
        let svc = Arc::new(offline_service(dir.path().to_path_buf()));

        // N concurrent offline lookups of the same card: all resolve with
        // the same error via the in-flight dedupe path.
        let mut handles = Vec::new();
        for _ in 0..5 {
            let svc = svc.clone();
            handles.push(tokio::spawn(async move { svc.get("GILA_800t").await }));
        }
        for h in handles {
            assert!(matches!(h.await.unwrap(), Err(ArtError::NotFound(_))));
        }
    }

    #[tokio::test]
    async fn cache_hit_returns_path_without_network() {
        let dir = tempfile::tempdir().unwrap();
        let svc = offline_service(dir.path().to_path_buf());
        tokio::fs::write(dir.path().join("GILA_800.jpg"), b"fake")
            .await
            .unwrap();

        let path = svc.get("GILA_800").await.expect("cached art");
        assert!(path.is_file());
    }

    #[tokio::test]
    async fn empty_card_id_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let svc = offline_service(dir.path().to_path_buf());
        assert!(matches!(svc.get("").await, Err(ArtError::NotFound(_))));
    }

    #[test]
    fn sanitize_strips_unsafe_chars() {
        assert_eq!(sanitize("TB_BaconShop_HERO_22"), "TB_BaconShop_HERO_22");
        assert_eq!(sanitize("../etc/passwd"), "etcpasswd");
    }

    /// Art lookups must work when awaited from outside a tokio context
    /// (the GTK main loop): the in-flight fetch runs on the shared runtime
    /// and the caller only awaits the watch channel.
    #[tokio::test]
    async fn get_waits_resolvably_of_caller_runtime() {
        let dir = tempfile::tempdir().unwrap();
        let svc = Arc::new(offline_service(dir.path().to_path_buf()));
        let rt = shared_runtime();

        // Kick off the fetch from the *current* runtime; spawn_fetch must
        // run on shared_runtime(), not the caller's.
        let res = rt
            .spawn(async move { svc.get("NO_NET_ID").await })
            .await
            .expect("join");
        assert!(matches!(res, Err(ArtError::NotFound(_))));
    }

    #[test]
    fn golden_base_id_fallback() {
        assert_eq!(CardArtService::base_id("TEAM_006_G"), Some("TEAM_006"));
        assert_eq!(CardArtService::base_id("CS2_041"), None);
    }
}
