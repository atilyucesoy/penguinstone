//! Live Hearthstone Arena class, card, and Legendary Bucket statistics.
//!
//! Fetches current-patch Arena performance from Firestone's public static S3 feed
//! (`static.zerotoheroes.com/api/arena/stats/`), covering both Classic Arena
//! (`arena`) and Underground Arena (`arena-underground`).
//!
//! Data is cached on disk (`~/.cache/battlegrounds-tracker/`) with a 6-hour TTL
//! and fetched lazily in the background when the user enters the Arena Draft screen.

use std::collections::{HashMap, HashSet};
use std::env;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, SystemTime};

use serde::Deserialize;
use tracing::{debug, info, warn};

const ARENA_STATS_BASE_URL: &str = "https://static.zerotoheroes.com/api/arena/stats";
const CACHE_TTL: Duration = Duration::from_secs(6 * 3600);
const MIN_CLASS_DRAWN_SAMPLE: u32 = 200;

/// Monotonic revision bumped whenever fresh Arena stats finish loading.
pub static ARENA_STATS_REV: AtomicU64 = AtomicU64::new(0);

/// Classic Arena (`GT_ARENA`) vs. Underground Arena (`GT_UNDERGROUND_ARENA`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArenaMode {
    Classic,
    Underground,
}

impl ArenaMode {
    #[must_use]
    pub const fn api_slug(self) -> &'static str {
        match self {
            Self::Classic => "arena",
            Self::Underground => "arena-underground",
        }
    }

    #[must_use]
    pub const fn from_underground(underground: bool) -> Self {
        if underground {
            Self::Underground
        } else {
            Self::Classic
        }
    }
}

/// Computed performance statistics for one Arena class (Hero Pick screen).
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaClassStat {
    pub player_class: String,
    /// Raw Firestone winrate (`0.0`..`100.0`).
    pub raw_winrate_pct: f64,
    /// 50%-centered winrate (removes Firestone's ~+5.5% tracker-user bias so
    /// numbers match global Arena winrate tables like HSReplay).
    pub winrate_pct: f64,
    /// 1-based class rank across all Arena classes (`1` = strongest).
    pub rank: u8,
    pub total_classes: u8,
    pub total_games: u32,
    /// Tier ranking (`1 = S`, `2 = A`, `3 = B`, `4 = C`, `5 = D`).
    pub tier: i32,
}

impl ArenaClassStat {
    #[must_use]
    pub const fn tier_letter(&self) -> char {
        tier_to_letter(self.tier)
    }

    #[must_use]
    pub const fn tier_css_class(&self) -> &'static str {
        tier_to_css(self.tier)
    }
}

/// Computed performance statistics for one Arena card or Legendary Bucket.
#[derive(Debug, Clone, PartialEq)]
pub struct ArenaCardStat {
    pub card_id: String,
    /// Winrate of decks containing this card (`0.0`..`100.0`).
    pub deck_winrate_pct: f64,
    /// Winrate when this card is drawn (`0.0`..`100.0`), if available.
    pub drawn_winrate_pct: Option<f64>,
    pub deck_games: u32,
    pub drawn_games: u32,
    /// Tier ranking (`1 = S`, `2 = A`, `3 = B`, `4 = C`, `5 = D`).
    pub tier: i32,
    /// `true` when this score comes from a Legendary Bucket package (`bucketGames`).
    pub is_bucket: bool,
}

impl ArenaCardStat {
    #[must_use]
    pub const fn tier_letter(&self) -> char {
        tier_to_letter(self.tier)
    }

    #[must_use]
    pub const fn tier_css_class(&self) -> &'static str {
        tier_to_css(self.tier)
    }

    /// Primary winrate used to rank options against each other (Deck / Bucket WR).
    #[must_use]
    pub fn primary_score(&self) -> f64 {
        self.deck_winrate_pct
    }
}

#[must_use]
pub const fn tier_to_letter(tier: i32) -> char {
    match tier {
        1 => 'S',
        2 => 'A',
        3 => 'B',
        4 => 'C',
        _ => 'D',
    }
}

#[must_use]
pub const fn tier_to_css(tier: i32) -> &'static str {
    match tier {
        1 => "tier-s",
        2 => "tier-a",
        3 => "tier-b",
        4 => "tier-c",
        _ => "tier-d",
    }
}

/// Map a Hearthstone hero `card_id` (or class name) to Firestone's lowercase
/// Arena class slug (`"mage"`, `"deathknight"`, etc.).
#[must_use]
pub fn class_slug_from_hero_id(hero_card_id: &str) -> Option<&'static str> {
    let up = hero_card_id.trim().to_ascii_uppercase();
    // Standard hero prefixes (`HERO_01`..`HERO_11`, including skins like `HERO_08a`)
    if up.starts_with("HERO_01") || up == "WARRIOR" {
        return Some("warrior");
    }
    if up.starts_with("HERO_02") || up == "SHAMAN" {
        return Some("shaman");
    }
    if up.starts_with("HERO_03") || up == "ROGUE" {
        return Some("rogue");
    }
    if up.starts_with("HERO_04") || up == "PALADIN" {
        return Some("paladin");
    }
    if up.starts_with("HERO_05") || up == "HUNTER" {
        return Some("hunter");
    }
    if up.starts_with("HERO_06") || up == "DRUID" {
        return Some("druid");
    }
    if up.starts_with("HERO_07") || up == "WARLOCK" {
        return Some("warlock");
    }
    if up.starts_with("HERO_08") || up == "MAGE" {
        return Some("mage");
    }
    if up.starts_with("HERO_09") || up == "PRIEST" {
        return Some("priest");
    }
    if up.starts_with("HERO_10") || up == "DEMONHUNTER" || up == "DEMON_HUNTER" {
        return Some("demonhunter");
    }
    if up.starts_with("HERO_11") || up == "DEATHKNIGHT" || up == "DEATH_KNIGHT" {
        return Some("deathknight");
    }
    // Check cached card metadata (custom hero portraits / event skins)
    if let Some(cls) = crate::data::cards::card_class_for_id(hero_card_id) {
        return match cls.to_ascii_uppercase().as_str() {
            "WARRIOR" => Some("warrior"),
            "SHAMAN" => Some("shaman"),
            "ROGUE" => Some("rogue"),
            "PALADIN" => Some("paladin"),
            "HUNTER" => Some("hunter"),
            "DRUID" => Some("druid"),
            "WARLOCK" => Some("warlock"),
            "MAGE" => Some("mage"),
            "PRIEST" => Some("priest"),
            "DEMONHUNTER" => Some("demonhunter"),
            "DEATHKNIGHT" => Some("deathknight"),
            _ => None,
        };
    }
    None
}

// ---- Raw JSON wire types ----------------------------------------------------

#[derive(Debug, Deserialize)]
struct RawClassOverview {
    #[serde(default)]
    stats: Vec<RawClassEntry>,
}

#[derive(Debug, Deserialize)]
struct RawClassEntry {
    #[serde(rename = "playerClass")]
    player_class: String,
    #[serde(rename = "totalGames", default)]
    total_games: u32,
    #[serde(rename = "totalsWins", default)]
    total_wins: u32,
}

#[derive(Debug, Deserialize)]
struct RawCardStatsFile {
    #[serde(rename = "bucketGames", default)]
    bucket_games: Vec<RawBucketGame>,
    #[serde(default)]
    stats: Vec<RawCardEntry>,
}

#[derive(Debug, Deserialize)]
struct RawBucketGame {
    #[serde(rename = "legendaryCardId")]
    legendary_card_id: String,
    #[serde(rename = "packageCardIds", default)]
    package_card_ids: Vec<String>,
    #[serde(default)]
    games: u32,
    #[serde(default)]
    wins: u32,
}

#[derive(Debug, Deserialize)]
struct RawCardEntry {
    #[serde(rename = "cardId")]
    card_id: String,
    #[serde(default)]
    stats: RawCardNumbers,
}

#[derive(Debug, Default, Deserialize)]
struct RawCardNumbers {
    #[serde(rename = "decksWithCard", default)]
    decks_with_card: u32,
    #[serde(rename = "decksWithCardThenWin", default)]
    decks_with_card_then_win: u32,
    #[serde(rename = "inStartingDeck", default)]
    in_starting_deck: u32,
    #[serde(default)]
    wins: u32,
    #[serde(default)]
    drawn: u32,
    #[serde(rename = "drawnThenWin", default)]
    drawn_then_win: u32,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedCardContext {
    pub cards: HashMap<String, ArenaCardStat>,
    /// Keyed by `(legendary_card_id, sorted_package_card_ids)`.
    pub buckets: HashMap<(String, Vec<String>), ArenaCardStat>,
    /// Best fallback bucket per `legendary_card_id` (highest sample size).
    pub buckets_by_legendary: HashMap<String, ArenaCardStat>,
}

fn assign_percentile_tiers(sorted_scores: &[f64], score: f64) -> i32 {
    if sorted_scores.is_empty() {
        return 3;
    }
    let idx = sorted_scores.partition_point(|&v| v < score);
    let pct = (idx as f64) / (sorted_scores.len() as f64);
    if pct >= 0.88 {
        1 // S
    } else if pct >= 0.68 {
        2 // A
    } else if pct >= 0.38 {
        3 // B
    } else if pct >= 0.16 {
        4 // C
    } else {
        5 // D
    }
}

/// Parse Firestone's Arena class overview JSON into a class-slug map.
///
/// Firestone emits one entry per `(playerClass, playerHeroPower)` combination,
/// so alternate/dual-class hero powers with 1–10 games appear alongside the
/// main 20k–80k game class entry. We sum games, wins, and win distributions
/// across all entries for each `playerClass` so every class reflects its full
/// sample size.
pub fn parse_class_overview(json: &str) -> Option<HashMap<String, ArenaClassStat>> {
    let raw: RawClassOverview = serde_json::from_str(json).ok()?;
    if raw.stats.is_empty() {
        return None;
    }

    // Aggregate `(total_games, total_wins)` per class
    let mut agg: HashMap<String, (u64, u64)> = HashMap::new();
    let mut grand_games = 0u64;
    let mut grand_wins = 0u64;
    for e in raw.stats {
        if e.total_games == 0 {
            continue;
        }
        let cls = e.player_class.to_ascii_lowercase();
        let entry = agg.entry(cls).or_insert((0, 0));
        entry.0 += u64::from(e.total_games);
        entry.1 += u64::from(e.total_wins);
        grand_games += u64::from(e.total_games);
        grand_wins += u64::from(e.total_wins);
    }

    if agg.is_empty() || grand_games == 0 {
        return None;
    }

    // Firestone users average ~55.5% WR against the general playerbase; shift
    // by `(50.0 - global_mean)` so percentages match standard 50%-centered tables.
    let global_mean_wr = (grand_wins as f64 / grand_games as f64) * 100.0;
    let bias = global_mean_wr - 50.0;

    let mut entries: Vec<ArenaClassStat> = agg
        .into_iter()
        .map(|(player_class, (total_games, total_wins))| {
            let raw_wr = (total_wins as f64 / total_games as f64) * 100.0;
            ArenaClassStat {
                player_class,
                raw_winrate_pct: raw_wr,
                winrate_pct: (raw_wr - bias).clamp(0.0, 100.0),
                rank: 0,
                total_classes: 0,
                total_games: total_games.min(u64::from(u32::MAX)) as u32,
                tier: 3,
            }
        })
        .collect();

    entries.sort_by(|a, b| b.raw_winrate_pct.total_cmp(&a.raw_winrate_pct));
    let total_classes = entries.len().min(u8::MAX as usize) as u8;
    let mut scores: Vec<f64> = entries.iter().map(|e| e.raw_winrate_pct).collect();
    scores.sort_by(|a, b| a.total_cmp(b));
    for (idx, e) in entries.iter_mut().enumerate() {
        e.rank = (idx + 1).min(u8::MAX as usize) as u8;
        e.total_classes = total_classes;
        e.tier = assign_percentile_tiers(&scores, e.raw_winrate_pct);
    }

    let mut map = HashMap::with_capacity(entries.len());
    for e in entries {
        map.insert(e.player_class.clone(), e);
    }
    Some(map)
}

/// Parse Firestone's per-class (or `global`) Arena card & bucket stats JSON.
pub fn parse_card_stats(json: &str) -> Option<ParsedCardContext> {
    let raw: RawCardStatsFile = serde_json::from_str(json).ok()?;
    let mut cards_vec: Vec<ArenaCardStat> = Vec::with_capacity(raw.stats.len());
    for entry in raw.stats {
        let deck_games = if entry.stats.decks_with_card > 0 {
            entry.stats.decks_with_card
        } else {
            entry.stats.in_starting_deck
        };
        let deck_wins = if entry.stats.decks_with_card > 0 {
            entry.stats.decks_with_card_then_win
        } else {
            entry.stats.wins
        };
        if deck_games == 0 {
            continue;
        }
        let deck_wr = (f64::from(deck_wins) / f64::from(deck_games)) * 100.0;
        let drawn_wr = (entry.stats.drawn > 0)
            .then(|| (f64::from(entry.stats.drawn_then_win) / f64::from(entry.stats.drawn)) * 100.0);
        cards_vec.push(ArenaCardStat {
            card_id: entry.card_id,
            deck_winrate_pct: deck_wr,
            drawn_winrate_pct: drawn_wr,
            deck_games,
            drawn_games: entry.stats.drawn,
            tier: 3,
            is_bucket: false,
        });
    }

    let mut card_scores: Vec<f64> = cards_vec
        .iter()
        .filter(|c| c.deck_games >= 100)
        .map(ArenaCardStat::primary_score)
        .collect();
    if card_scores.is_empty() {
        card_scores = cards_vec.iter().map(ArenaCardStat::primary_score).collect();
    }
    card_scores.sort_by(|a, b| a.total_cmp(b));

    let mut ctx = ParsedCardContext::default();
    for mut c in cards_vec {
        c.tier = assign_percentile_tiers(&card_scores, c.primary_score());
        ctx.cards.insert(c.card_id.clone(), c);
    }

    // Parse Legendary Bucket packages
    let mut bucket_scores: Vec<f64> = raw
        .bucket_games
        .iter()
        .filter(|b| b.games >= 50)
        .map(|b| (f64::from(b.wins) / f64::from(b.games)) * 100.0)
        .collect();
    bucket_scores.sort_by(|a, b| a.total_cmp(b));

    for b in raw.bucket_games {
        if b.games == 0 {
            continue;
        }
        let wr = (f64::from(b.wins) / f64::from(b.games)) * 100.0;
        let mut pkg = b.package_card_ids;
        pkg.sort();
        let stat = ArenaCardStat {
            card_id: b.legendary_card_id.clone(),
            deck_winrate_pct: wr,
            drawn_winrate_pct: None,
            deck_games: b.games,
            drawn_games: 0,
            tier: assign_percentile_tiers(&bucket_scores, wr),
            is_bucket: true,
        };
        ctx.buckets
            .insert((b.legendary_card_id.clone(), pkg), stat.clone());
        let replace = ctx
            .buckets_by_legendary
            .get(&b.legendary_card_id)
            .is_none_or(|prev| stat.deck_games > prev.deck_games);
        if replace {
            ctx.buckets_by_legendary.insert(b.legendary_card_id, stat);
        }
    }

    Some(ctx)
}

// ---- Service singleton ------------------------------------------------------

pub struct ArenaStatsService {
    classes: RwLock<HashMap<ArenaMode, HashMap<String, ArenaClassStat>>>,
    cards: RwLock<HashMap<(ArenaMode, String), ParsedCardContext>>,
    in_flight: Mutex<HashSet<String>>,
    cache_dir: PathBuf,
}

impl ArenaStatsService {
    pub fn global() -> &'static Arc<Self> {
        static INSTANCE: OnceLock<Arc<ArenaStatsService>> = OnceLock::new();
        INSTANCE.get_or_init(|| Arc::new(Self::new()))
    }

    #[must_use]
    pub fn new() -> Self {
        let cache_dir = env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("battlegrounds-tracker");

        let svc = Self {
            classes: RwLock::new(HashMap::new()),
            cards: RwLock::new(HashMap::new()),
            in_flight: Mutex::new(HashSet::new()),
            cache_dir,
        };
        // Pre-warm from disk cache if available (non-blocking, instant)
        for mode in [ArenaMode::Classic, ArenaMode::Underground] {
            svc.load_classes_from_disk(mode);
            svc.load_cards_from_disk(mode, "global");
        }
        svc
    }

    fn class_cache_path(&self, mode: ArenaMode) -> PathBuf {
        self.cache_dir
            .join(format!("arena-{}-classes.json", mode.api_slug()))
    }

    fn card_cache_path(&self, mode: ArenaMode, context: &str) -> PathBuf {
        self.cache_dir
            .join(format!("arena-{}-cards-{context}.json", mode.api_slug()))
    }

    fn is_fresh(path: &PathBuf) -> bool {
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < CACHE_TTL)
    }

    fn load_classes_from_disk(&self, mode: ArenaMode) -> bool {
        let path = self.class_cache_path(mode);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return false;
        };
        let Some(parsed) = parse_class_overview(&raw) else {
            return false;
        };
        if let Ok(mut guard) = self.classes.write() {
            guard.insert(mode, parsed);
        }
        true
    }

    fn load_cards_from_disk(&self, mode: ArenaMode, context: &str) -> bool {
        let path = self.card_cache_path(mode, context);
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return false;
        };
        let Some(parsed) = parse_card_stats(&raw) else {
            return false;
        };
        if let Ok(mut guard) = self.cards.write() {
            guard.insert((mode, context.to_string()), parsed);
        }
        true
    }

    /// Look up class stats for a Hero Pick option (`hero_card_id` -> class stats).
    /// Automatically schedules a background refresh if missing or stale.
    pub fn lookup_hero(self: &Arc<Self>, mode: ArenaMode, hero_card_id: &str) -> Option<ArenaClassStat> {
        self.ensure_classes(mode);
        let slug = class_slug_from_hero_id(hero_card_id)?;
        let guard = self.classes.read().ok()?;
        guard.get(&mode)?.get(slug).cloned()
    }

    /// Look up card or Legendary Bucket stats for a Card Pick option.
    /// Prefers class-specific stats (falling back to `global` when drawn sample < 200).
    pub fn lookup_card(
        self: &Arc<Self>,
        mode: ArenaMode,
        class_slug: Option<&str>,
        card_id: &str,
        package_card_ids: &[String],
    ) -> Option<ArenaCardStat> {
        self.ensure_cards(mode, "global");
        if let Some(cls) = class_slug {
            self.ensure_cards(mode, cls);
        }

        let guard = self.cards.read().ok()?;

        // Build candidate IDs so Core/Legacy reprints (e.g. `CORE_REV_023` <-> `REV_023`)
        // always resolve to Firestone's base card ID.
        let candidates = candidate_card_ids(card_id);

        // 1. Legendary Bucket lookup when package cards are attached
        if !package_card_ids.is_empty() {
            let mut sorted_pkg = package_card_ids.to_vec();
            sorted_pkg.sort();
            let contexts: Vec<&str> = class_slug
                .into_iter()
                .chain(std::iter::once("global"))
                .collect();
            for ctx_name in contexts {
                if let Some(ctx) = guard.get(&(mode, ctx_name.to_string())) {
                    for cid in &candidates {
                        if let Some(b) = ctx.buckets.get(&(cid.clone(), sorted_pkg.clone())) {
                            return Some(b.clone());
                        }
                        if let Some(b) = ctx.buckets_by_legendary.get(cid) {
                            return Some(b.clone());
                        }
                    }
                }
            }
        }

        // 2. Class-specific card stats when enough games exist
        if let Some(cls) = class_slug
            && let Some(ctx) = guard.get(&(mode, cls.to_string()))
        {
            for cid in &candidates {
                if let Some(stat) = ctx.cards.get(cid)
                    && (stat.drawn_games >= MIN_CLASS_DRAWN_SAMPLE || stat.deck_games >= 400)
                {
                    return Some(stat.clone());
                }
            }
        }

        // 3. Global fallback (or class stat if global isn't loaded yet)
        if let Some(ctx) = guard.get(&(mode, "global".to_string())) {
            for cid in &candidates {
                if let Some(stat) = ctx.cards.get(cid) {
                    return Some(stat.clone());
                }
            }
        }
        if let Some(cls) = class_slug
            && let Some(ctx) = guard.get(&(mode, cls.to_string()))
        {
            for cid in &candidates {
                if let Some(stat) = ctx.cards.get(cid) {
                    return Some(stat.clone());
                }
            }
        }
        None
    }

    /// Ensure class overview stats for `mode` are loaded/refreshed in background.
    pub fn ensure_classes(self: &Arc<Self>, mode: ArenaMode) {
        let path = self.class_cache_path(mode);
        let has_mem = self
            .classes
            .read()
            .map(|g| g.contains_key(&mode))
            .unwrap_or(false);
        if !has_mem {
            let _ = self.load_classes_from_disk(mode);
        }
        if has_mem && Self::is_fresh(&path) {
            return;
        }
        let key = format!("classes:{}", mode.api_slug());
        if !self.claim_fetch(&key) {
            return;
        }
        let svc = Arc::clone(self);
        let url = format!(
            "{ARENA_STATS_BASE_URL}/classes/{}/last-patch/overview.gz.json",
            mode.api_slug()
        );
        std::thread::Builder::new()
            .name(format!("arena-cls-{}", mode.api_slug()))
            .spawn(move || {
                if let Some(body) = fetch_json_blocking(&url)
                    && let Some(parsed) = parse_class_overview(&body)
                {
                    let _ = std::fs::create_dir_all(&svc.cache_dir);
                    let _ = std::fs::write(&path, &body);
                    let count = parsed.len();
                    if let Ok(mut g) = svc.classes.write() {
                        g.insert(mode, parsed);
                    }
                    ARENA_STATS_REV.fetch_add(1, Ordering::Relaxed);
                    info!("Arena class stats loaded ({}, {count} classes)", mode.api_slug());
                }
                svc.release_fetch(&key);
            })
            .ok();
    }

    /// Ensure card & bucket stats for `(mode, context)` are loaded/refreshed in background.
    pub fn ensure_cards(self: &Arc<Self>, mode: ArenaMode, context: &str) {
        let ctx_lower = context.to_ascii_lowercase();
        let path = self.card_cache_path(mode, &ctx_lower);
        let has_mem = self
            .cards
            .read()
            .map(|g| g.contains_key(&(mode, ctx_lower.clone())))
            .unwrap_or(false);
        if !has_mem {
            let _ = self.load_cards_from_disk(mode, &ctx_lower);
        }
        if has_mem && Self::is_fresh(&path) {
            return;
        }
        let key = format!("cards:{}:{ctx_lower}", mode.api_slug());
        if !self.claim_fetch(&key) {
            return;
        }
        let svc = Arc::clone(self);
        let url = format!(
            "{ARENA_STATS_BASE_URL}/cards/{}/last-patch/{ctx_lower}.gz.json",
            mode.api_slug()
        );
        std::thread::Builder::new()
            .name(format!("arena-cards-{ctx_lower}"))
            .spawn(move || {
                if let Some(body) = fetch_json_blocking(&url)
                    && let Some(parsed) = parse_card_stats(&body)
                {
                    let _ = std::fs::create_dir_all(&svc.cache_dir);
                    let _ = std::fs::write(&path, &body);
                    let n_cards = parsed.cards.len();
                    let n_buckets = parsed.buckets.len();
                    if let Ok(mut g) = svc.cards.write() {
                        g.insert((mode, ctx_lower.clone()), parsed);
                    }
                    ARENA_STATS_REV.fetch_add(1, Ordering::Relaxed);
                    info!(
                        "Arena card stats loaded ({}/{ctx_lower}: {n_cards} cards, {n_buckets} buckets)",
                        mode.api_slug()
                    );
                }
                svc.release_fetch(&key);
            })
            .ok();
    }

    fn claim_fetch(&self, key: &str) -> bool {
        let Ok(mut set) = self.in_flight.lock() else {
            return false;
        };
        set.insert(key.to_string())
    }

    fn release_fetch(&self, key: &str) {
        if let Ok(mut set) = self.in_flight.lock() {
            set.remove(key);
        }
    }
}

impl Default for ArenaStatsService {
    fn default() -> Self {
        Self::new()
    }
}

/// Candidate card IDs to probe in Firestone's Arena stats map (handles `CORE_`
/// reprints such as `CORE_REV_023` -> `REV_023` and other set reprints by name).
fn candidate_card_ids(card_id: &str) -> Vec<String> {
    let mut out = vec![card_id.to_string()];
    if let Some(stripped) = card_id.strip_prefix("CORE_") {
        out.push(stripped.to_string());
    } else {
        out.push(format!("CORE_{card_id}"));
    }
    for sib in crate::data::cards::sibling_card_ids_by_name(card_id) {
        if !out.contains(&sib) {
            out.push(sib);
        }
    }
    out
}

fn fetch_json_blocking(url: &str) -> Option<String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    rt.block_on(async {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent("PenguinStone-ArenaStats")
            .build()
            .ok()?;
        let resp = match client.get(url).send().await {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                debug!("Arena stats HTTP {} for {url}", r.status());
                return None;
            }
            Err(e) => {
                debug!("Arena stats fetch failed for {url}: {e}");
                return None;
            }
        };
        let bytes = resp.bytes().await.ok()?;
        if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
            // Transparent gzip fallback if server sent raw compressed bytes
            let out = std::process::Command::new("gzip")
                .args(["-dc"])
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .and_then(|mut child| {
                    use std::io::Write;
                    if let Some(mut stdin) = child.stdin.take() {
                        let _ = stdin.write_all(&bytes);
                    }
                    child.wait_with_output()
                });
            match out {
                Ok(o) if o.status.success() => String::from_utf8(o.stdout).ok(),
                _ => {
                    warn!("Arena stats: gzip decompression failed for {url}");
                    None
                }
            }
        } else {
            String::from_utf8(bytes.to_vec()).ok()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_standard_hero_card_ids_to_class_slugs() {
        assert_eq!(class_slug_from_hero_id("HERO_08"), Some("mage"));
        assert_eq!(class_slug_from_hero_id("HERO_08a"), Some("mage"));
        assert_eq!(class_slug_from_hero_id("HERO_11"), Some("deathknight"));
        assert_eq!(class_slug_from_hero_id("HERO_10"), Some("demonhunter"));
        assert_eq!(class_slug_from_hero_id("HERO_01"), Some("warrior"));
        assert_eq!(class_slug_from_hero_id("UNKNOWN_CARD"), None);
    }

    #[test]
    fn parses_class_overview_and_aggregates_hero_powers() {
        let sample = r#"{
            "stats": [
                {"playerClass": "deathknight", "totalGames": 1000, "totalsWins": 580, "winsDistribution": [{"wins": 5, "total": 60}, {"wins": 3, "total": 40}]},
                {"playerClass": "deathknight", "totalGames": 2, "totalsWins": 0, "winsDistribution": [{"wins": 0, "total": 2}]},
                {"playerClass": "mage", "totalGames": 1000, "totalsWins": 520, "winsDistribution": [{"wins": 4, "total": 50}, {"wins": 2, "total": 50}]},
                {"playerClass": "mage", "totalGames": 1, "totalsWins": 1, "winsDistribution": [{"wins": 1, "total": 1}]},
                {"playerClass": "priest", "totalGames": 1000, "totalsWins": 440, "winsDistribution": [{"wins": 2, "total": 80}, {"wins": 0, "total": 20}]}
            ]
        }"#;
        let parsed = parse_class_overview(sample).expect("valid overview");
        let dk = &parsed["deathknight"];
        let mage = &parsed["mage"];
        let priest = &parsed["priest"];
        assert_eq!(dk.total_games, 1002);
        assert!((dk.raw_winrate_pct - 57.88).abs() < 0.05);
        assert_eq!(dk.rank, 1);
        assert_eq!(mage.total_games, 1001);
        assert_eq!(mage.rank, 2);
        assert_eq!(priest.rank, 3);
        assert!(dk.tier < priest.tier);
    }

    #[test]
    fn resolves_core_reprint_card_ids() {
        let ids = candidate_card_ids("CORE_REV_023");
        assert_eq!(ids[0], "CORE_REV_023");
        assert_eq!(ids[1], "REV_023");
    }

    #[test]
    fn parses_card_stats_and_legendary_buckets() {
        let sample = r#"{
            "bucketGames": [
                {"legendaryCardId": "TTN_071", "packageCardIds": ["YOG_507", "TTN_476"], "games": 1000, "wins": 590}
            ],
            "stats": [
                {"cardId": "BE_044", "stats": {"decksWithCard": 1000, "decksWithCardThenWin": 560, "drawn": 500, "drawnThenWin": 295}},
                {"cardId": "CS2_029", "stats": {"decksWithCard": 1000, "decksWithCardThenWin": 480, "drawn": 500, "drawnThenWin": 235}}
            ]
        }"#;
        let ctx = parse_card_stats(sample).expect("valid cards");
        let be = &ctx.cards["BE_044"];
        assert!((be.deck_winrate_pct - 56.0).abs() < 0.01);
        assert!((be.drawn_winrate_pct.unwrap() - 59.0).abs() < 0.01);

        let key = (
            "TTN_071".to_string(),
            vec!["TTN_476".to_string(), "YOG_507".to_string()],
        );
        let bucket = ctx.buckets.get(&key).expect("sorted bucket match");
        assert!(bucket.is_bucket);
        assert!((bucket.deck_winrate_pct - 59.0).abs() < 0.01);
    }
}
