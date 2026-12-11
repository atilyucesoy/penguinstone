//! Live Battlegrounds hero tier list and winrate statistics across MMR brackets.
//!
//! Fetches current-patch hero performance from Firestone's public static S3 feed
//! (`static.zerotoheroes.com/api/bgs/hero-stats/`), covering All MMR, Top 25%,
//! Top 10%, and Top 1% lobbies, plus live MMR percentile cutoffs.
//!
//! Data is cached on disk (`~/.cache/battlegrounds-tracker/`) with a 2-hour TTL
//! and prefetched on startup so Hero Selection renders immediately with zero lag.

use std::collections::HashMap;
use std::env;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};

const STATS_BASE_URL: &str = "https://static.zerotoheroes.com/api/bgs/hero-stats";
const CACHE_TTL: Duration = Duration::from_secs(2 * 3600);

/// Supported Battlegrounds MMR brackets for hero tier rankings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MmrBracket {
    /// All Battlegrounds lobbies (`mmr-100`).
    #[default]
    All,
    /// Top 25% MMR lobbies (`mmr-25`, typically ~6,000+ MMR).
    Top25,
    /// Top 10% MMR lobbies (`mmr-10`, typically ~7,200+ MMR).
    Top10,
    /// Top 1% high-MMR lobbies (`mmr-1`, typically ~10,000+ MMR).
    Top1,
}

impl MmrBracket {
    /// All brackets in display order.
    pub const ALL: &'static [MmrBracket] = &[
        MmrBracket::All,
        MmrBracket::Top25,
        MmrBracket::Top10,
        MmrBracket::Top1,
    ];

    /// Percentile integer used in Firestone's URL path (`mmr-{percentile}`).
    #[must_use]
    pub const fn percentile(self) -> u8 {
        match self {
            Self::All => 100,
            Self::Top25 => 25,
            Self::Top10 => 10,
            Self::Top1 => 1,
        }
    }

    /// Stable config key persisted in `layout.json`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Top25 => "top25",
            Self::Top10 => "top10",
            Self::Top1 => "top1",
        }
    }

    /// Parse a persisted config key, defaulting to [`MmrBracket::All`].
    #[must_use]
    pub fn from_key(key: &str) -> Self {
        match key.trim().to_ascii_lowercase().as_str() {
            "top25" | "25" => Self::Top25,
            "top10" | "10" => Self::Top10,
            "top1" | "1" => Self::Top1,
            _ => Self::All,
        }
    }

    /// Short UI pill label.
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Top25 => "Top 25%",
            Self::Top10 => "Top 10%",
            Self::Top1 => "Top 1%",
        }
    }

    /// Format pill label including live MMR threshold when known (e.g. `Top 10% (7.2k+)`).
    #[must_use]
    pub fn label_with_cutoff(self, cutoff_mmr: Option<u32>) -> String {
        match (self, cutoff_mmr) {
            (Self::All, _) => "All MMR".to_string(),
            (_, Some(mmr)) if mmr >= 1000 => {
                format!("{} ({:.1}k+)", self.short_label(), mmr as f64 / 1000.0)
            }
            (_, Some(mmr)) if mmr > 0 => format!("{} ({}+)", self.short_label(), mmr),
            _ => self.short_label().to_string(),
        }
    }
}

/// Computed hero performance statistics within a single MMR bracket.
#[derive(Debug, Clone, PartialEq)]
pub struct HeroBracketStat {
    /// Tier ranking (`1 = S`, `2 = A`, `3 = B`, `4 = C`, `5 = D`).
    pub tier: i32,
    /// Mean final placement (`1.0` = always 1st, `8.0` = always 8th; lower is better).
    pub avg_placement: f64,
    /// Top-4 winrate percentage (`0.0..=100.0`).
    pub top4_rate: f64,
    /// 1st-place winrate percentage (`0.0..=100.0`).
    pub win_rate_1st: f64,
    /// Pick rate percentage (`0.0..=100.0`, `totalPicked / totalOffered`).
    pub pick_rate: f64,
    /// Number of recorded games in this bracket.
    pub data_points: u32,
}

impl HeroBracketStat {
    /// Letter grade (`S`, `A`, `B`, `C`, `D`).
    #[must_use]
    pub const fn tier_letter(&self) -> char {
        match self.tier {
            1 => 'S',
            2 => 'A',
            3 => 'B',
            4 => 'C',
            _ => 'D',
        }
    }

    /// CSS class for tier badge coloring.
    #[must_use]
    pub const fn tier_css_class(&self) -> &'static str {
        match self.tier {
            1 => "tier-s",
            2 => "tier-a",
            3 => "tier-b",
            4 => "tier-c",
            _ => "tier-d",
        }
    }

    /// True when the bracket has a small sample size (`< 30` games), e.g. Top 1% right after a patch.
    #[must_use]
    pub const fn is_low_sample(&self) -> bool {
        self.data_points < 30
    }
}

/// Multi-MMR statistics bundle for one offered hero.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HeroMultiMmrStats {
    /// Per-bracket stats for this hero.
    pub brackets: HashMap<MmrBracket, HeroBracketStat>,
    /// Live MMR cutoffs (e.g. `Top10 => 7246`, `Top1 => 10293`).
    pub mmr_cutoffs: HashMap<MmrBracket, u32>,
}

impl HeroMultiMmrStats {
    /// Look up stats for `bracket`, falling back to `All` if that bracket has no games for this hero.
    #[must_use]
    pub fn get(&self, bracket: MmrBracket) -> Option<&HeroBracketStat> {
        self.brackets
            .get(&bracket)
            .or_else(|| self.brackets.get(&MmrBracket::All))
    }

    /// Exact stats for `bracket` without falling back.
    #[must_use]
    pub fn get_exact(&self, bracket: MmrBracket) -> Option<&HeroBracketStat> {
        self.brackets.get(&bracket)
    }

    /// Returns the contrasting bracket for High-MMR vs All-MMR differentiation:
    /// - When viewing `All`, compares against High MMR (`Top10` if >= 15 games, else `Top25`, else `Top10`).
    /// - When viewing a High MMR bracket (`Top25`, `Top10`, `Top1`), compares against `All`.
    #[must_use]
    pub fn comparison_for(&self, selected: MmrBracket) -> Option<(MmrBracket, &HeroBracketStat)> {
        match selected {
            MmrBracket::All => {
                if let Some(s) = self.brackets.get(&MmrBracket::Top10)
                    && s.data_points >= 15
                {
                    return Some((MmrBracket::Top10, s));
                }
                if let Some(s) = self.brackets.get(&MmrBracket::Top25) {
                    return Some((MmrBracket::Top25, s));
                }
                self.brackets
                    .get(&MmrBracket::Top10)
                    .map(|s| (MmrBracket::Top10, s))
            }
            MmrBracket::Top25 | MmrBracket::Top10 | MmrBracket::Top1 => self
                .brackets
                .get(&MmrBracket::All)
                .map(|s| (MmrBracket::All, s)),
        }
    }
}

/// Normalize a hero card ID (including skins like `TB_BaconShop_HERO_93_SKIN_D`)
/// to its base Battlegrounds hero card ID used by Firestone's stats feed.
#[must_use]
pub fn normalize_hero_card_id(card_id: &str) -> String {
    let base = if let Some(idx) = card_id.find("_SKIN_") {
        &card_id[..idx]
    } else {
        card_id
    };
    base.strip_suffix("_G").unwrap_or(base).to_string()
}

// =============================================================================
// Firestone JSON Schema
// =============================================================================

#[derive(Debug, Deserialize)]
struct RawMmrPercentile {
    percentile: u8,
    mmr: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawHeroStatsResponse {
    #[serde(default)]
    hero_stats: Vec<RawHeroStat>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawHeroStat {
    hero_card_id: String,
    #[serde(default)]
    data_points: u32,
    #[serde(default)]
    total_offered: u32,
    #[serde(default)]
    total_picked: u32,
    #[serde(default)]
    average_position: f64,
    #[serde(default)]
    placement_distribution: Vec<RawPlacementBin>,
}

#[derive(Debug, Deserialize)]
struct RawPlacementBin {
    rank: u8,
    #[serde(default)]
    percentage: f64,
}

/// Parse a raw Firestone `overview-from-hourly.gz.json` payload into a map of
/// normalized hero card ID -> [`HeroBracketStat`], computing dynamic S/A/B/C/D tiers.
pub fn parse_bracket_stats(json: &str) -> Option<HashMap<String, HeroBracketStat>> {
    let parsed: RawHeroStatsResponse = serde_json::from_str(json).ok()?;
    if parsed.hero_stats.is_empty() {
        return None;
    }

    // Build baseline mean & std_dev from well-sampled heroes (>= 30 games); if a patch
    // just launched and < 10 heroes have >= 30 games (e.g. Top 1%), use all heroes > 0.
    let mut sample_avgs: Vec<f64> = parsed
        .hero_stats
        .iter()
        .filter(|h| h.data_points >= 30 && h.average_position > 0.0)
        .map(|h| h.average_position)
        .collect();
    if sample_avgs.len() < 10 {
        sample_avgs = parsed
            .hero_stats
            .iter()
            .filter(|h| h.data_points > 0 && h.average_position > 0.0)
            .map(|h| h.average_position)
            .collect();
    }
    if sample_avgs.is_empty() {
        return None;
    }

    let n = sample_avgs.len() as f64;
    let mean = sample_avgs.iter().sum::<f64>() / n;
    let variance = sample_avgs.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
    let sd = variance.sqrt().max(0.08);

    let mut out = HashMap::with_capacity(parsed.hero_stats.len());
    for h in parsed.hero_stats {
        if h.data_points == 0 || h.average_position <= 0.0 {
            continue;
        }
        let avg = h.average_position;
        let tier = if avg <= mean - 1.5 * sd {
            1 // S
        } else if avg <= mean - 0.5 * sd {
            2 // A
        } else if avg <= mean + 0.5 * sd {
            3 // B
        } else if avg <= mean + 1.25 * sd {
            4 // C
        } else {
            5 // D
        };

        let top4_rate: f64 = h
            .placement_distribution
            .iter()
            .filter(|b| (1..=4).contains(&b.rank))
            .map(|b| b.percentage)
            .sum();
        let win_rate_1st: f64 = h
            .placement_distribution
            .iter()
            .find(|b| b.rank == 1)
            .map(|b| b.percentage)
            .unwrap_or(0.0);
        let pick_rate = if h.total_offered > 0 {
            (100.0 * h.total_picked as f64 / h.total_offered as f64).clamp(0.0, 100.0)
        } else {
            0.0
        };

        let key = normalize_hero_card_id(&h.hero_card_id);
        out.insert(
            key,
            HeroBracketStat {
                tier,
                avg_placement: avg,
                top4_rate: top4_rate.clamp(0.0, 100.0),
                win_rate_1st: win_rate_1st.clamp(0.0, 100.0),
                pick_rate,
                data_points: h.data_points,
            },
        );
    }

    (!out.is_empty()).then_some(out)
}

fn parse_percentiles(json: &str) -> HashMap<MmrBracket, u32> {
    let mut map = HashMap::new();
    let Ok(items) = serde_json::from_str::<Vec<RawMmrPercentile>>(json) else {
        return map;
    };
    for item in items {
        let bracket = match item.percentile {
            100 => MmrBracket::All,
            25 => MmrBracket::Top25,
            10 => MmrBracket::Top10,
            1 => MmrBracket::Top1,
            _ => continue,
        };
        map.insert(bracket, item.mmr);
    }
    map
}

// =============================================================================
// Cached Async Service
// =============================================================================

#[derive(Debug, Default)]
struct StatsStore {
    by_bracket: HashMap<MmrBracket, HashMap<String, HeroBracketStat>>,
    mmr_cutoffs: HashMap<MmrBracket, u32>,
    last_loaded: Option<SystemTime>,
}

/// Shared service caching Battlegrounds hero tier stats across all MMR brackets.
#[derive(Clone, Default)]
pub struct BgHeroStatsService {
    store: Arc<RwLock<StatsStore>>,
}

impl BgHeroStatsService {
    /// Process-wide singleton seeded from disk cache and prefetched at startup.
    #[must_use]
    pub fn global() -> &'static Self {
        static INSTANCE: OnceLock<BgHeroStatsService> = OnceLock::new();
        INSTANCE.get_or_init(Self::new)
    }

    /// Create a new service, immediately seeding from any warm disk cache.
    #[must_use]
    pub fn new() -> Self {
        let svc = Self::default();
        svc.load_from_disk_cache();
        svc
    }

    fn cache_dir() -> Option<PathBuf> {
        env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .map(|base| base.join("battlegrounds-tracker"))
    }

    fn bracket_cache_path(bracket: MmrBracket) -> Option<PathBuf> {
        Self::cache_dir().map(|d| d.join(format!("bg-hero-stats-mmr-{}.json", bracket.percentile())))
    }

    fn percentiles_cache_path() -> Option<PathBuf> {
        Self::cache_dir().map(|d| d.join("bg-hero-percentiles.json"))
    }

    fn is_fresh(path: &PathBuf) -> bool {
        std::fs::metadata(path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age < CACHE_TTL)
    }

    /// Seed in-memory store from existing disk cache files (if any).
    fn load_from_disk_cache(&self) {
        let Ok(mut store) = self.store.write() else {
            return;
        };
        if let Some(p) = Self::percentiles_cache_path()
            && let Ok(txt) = std::fs::read_to_string(&p)
        {
            store.mmr_cutoffs = parse_percentiles(&txt);
        }
        for &bracket in MmrBracket::ALL {
            if let Some(p) = Self::bracket_cache_path(bracket)
                && let Ok(txt) = std::fs::read_to_string(&p)
                && let Some(parsed) = parse_bracket_stats(&txt)
            {
                store.by_bracket.insert(bracket, parsed);
            }
        }
    }

    /// Prefetch (or refresh when stale / after a new patch) all 4 MMR brackets
    /// and live MMR cutoffs concurrently.
    pub async fn ensure_loaded(&self, force: bool) {
        if !force {
            let needs_fetch = {
                let Ok(store) = self.store.read() else {
                    return;
                };
                let missing = store.by_bracket.len() < MmrBracket::ALL.len();
                let mem_stale = store
                    .last_loaded
                    .and_then(|t| t.elapsed().ok())
                    .is_none_or(|age| age >= CACHE_TTL);
                let disk_fresh = Self::bracket_cache_path(MmrBracket::All)
                    .is_some_and(|p| Self::is_fresh(&p));
                missing || (mem_stale && !disk_fresh)
            };
            if !needs_fetch {
                return;
            }
        }

        let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .user_agent("PenguinStone-HeroStats")
            .build()
        else {
            return;
        };

        let u_pct = format!("{STATS_BASE_URL}/last-patch/mmr-percentiles.gz.json");
        let u_all = format!("{STATS_BASE_URL}/mmr-100/last-patch/overview-from-hourly.gz.json");
        let u_25 = format!("{STATS_BASE_URL}/mmr-25/last-patch/overview-from-hourly.gz.json");
        let u_10 = format!("{STATS_BASE_URL}/mmr-10/last-patch/overview-from-hourly.gz.json");
        let u_1 = format!("{STATS_BASE_URL}/mmr-1/last-patch/overview-from-hourly.gz.json");

        let (pct_res, r_all, r_25, r_10, r_1) = tokio::join!(
            fetch_text(&client, &u_pct),
            fetch_text(&client, &u_all),
            fetch_text(&client, &u_25),
            fetch_text(&client, &u_10),
            fetch_text(&client, &u_1),
        );

        if let Some(dir) = Self::cache_dir() {
            let _ = std::fs::create_dir_all(&dir);
        }

        let mut loaded_count = 0usize;
        if let Ok(mut store) = self.store.write() {
            if let Some(txt) = pct_res {
                let cutoffs = parse_percentiles(&txt);
                if !cutoffs.is_empty() {
                    if let Some(p) = Self::percentiles_cache_path() {
                        let _ = std::fs::write(p, &txt);
                    }
                    store.mmr_cutoffs = cutoffs;
                }
            }

            for (bracket, res) in [
                (MmrBracket::All, r_all),
                (MmrBracket::Top25, r_25),
                (MmrBracket::Top10, r_10),
                (MmrBracket::Top1, r_1),
            ] {
                if let Some(txt) = res
                    && let Some(parsed) = parse_bracket_stats(&txt)
                {
                    if let Some(p) = Self::bracket_cache_path(bracket) {
                        let _ = std::fs::write(p, &txt);
                    }
                    store.by_bracket.insert(bracket, parsed);
                    loaded_count += 1;
                }
            }

            if loaded_count > 0 {
                store.last_loaded = Some(SystemTime::now());
                info!(
                    "Loaded BG hero tier stats for {loaded_count}/4 MMR brackets (cutoffs: {:?})",
                    store.mmr_cutoffs
                );
            } else {
                warn!("Could not refresh BG hero tier stats (using disk cache if present)");
            }
        }
    }

    /// Look up multi-MMR stats for a hero card ID (automatically normalizing hero skins).
    #[must_use]
    pub fn lookup(&self, card_id: &str) -> Option<HeroMultiMmrStats> {
        let key = normalize_hero_card_id(card_id);
        let Ok(store) = self.store.read() else {
            return None;
        };
        let mut brackets = HashMap::new();
        for (&bracket, map) in &store.by_bracket {
            if let Some(stat) = map.get(&key) {
                brackets.insert(bracket, stat.clone());
            }
        }
        if brackets.is_empty() {
            return None;
        }
        Some(HeroMultiMmrStats {
            brackets,
            mmr_cutoffs: store.mmr_cutoffs.clone(),
        })
    }
}

async fn fetch_text(client: &reqwest::Client, url: &str) -> Option<String> {
    let resp = match client.get(url).send().await {
        Ok(r) => r,
        Err(e) => {
            debug!("BG hero stats fetch failed for {url}: {e}");
            return None;
        }
    };
    if !resp.status().is_success() {
        debug!("BG hero stats HTTP {} for {url}", resp.status());
        return None;
    }
    resp.text().await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_hero_skin_ids() {
        assert_eq!(
            normalize_hero_card_id("TB_BaconShop_HERO_93_SKIN_D"),
            "TB_BaconShop_HERO_93"
        );
        assert_eq!(
            normalize_hero_card_id("TB_BaconShop_HERO_15"),
            "TB_BaconShop_HERO_15"
        );
        assert_eq!(
            normalize_hero_card_id("BG20_HERO_101_SKIN_B"),
            "BG20_HERO_101"
        );
    }

    #[test]
    fn parses_stats_and_assigns_relative_tiers() {
        // 12 heroes spanning strong (3.5) to weak (4.8) so stddev tiering produces S..D
        let entries: Vec<String> = [
            ("HERO_S", 3.45, 22.0, 18.0, 16.0, 12.0),
            ("HERO_A", 3.80, 16.0, 16.0, 15.0, 14.0),
            ("HERO_B1", 4.00, 14.0, 14.0, 14.0, 14.0),
            ("HERO_B2", 4.05, 13.0, 13.0, 14.0, 14.0),
            ("HERO_B3", 4.10, 12.0, 13.0, 13.0, 14.0),
            ("HERO_B4", 4.12, 12.0, 13.0, 13.0, 13.0),
            ("HERO_B5", 4.15, 12.0, 12.0, 13.0, 13.0),
            ("HERO_C1", 4.30, 10.0, 11.0, 12.0, 13.0),
            ("HERO_C2", 4.35, 10.0, 11.0, 12.0, 12.0),
            ("HERO_D", 4.85, 6.0, 8.0, 9.0, 10.0),
        ]
        .iter()
        .map(|(id, avg, r1, r2, r3, r4)| {
            format!(
                r#"{{"heroCardId":"{id}","dataPoints":500,"totalOffered":1000,"totalPicked":500,"averagePosition":{avg},"placementDistribution":[{{"rank":1,"percentage":{r1}}},{{"rank":2,"percentage":{r2}}},{{"rank":3,"percentage":{r3}}},{{"rank":4,"percentage":{r4}}}]}}"#
            )
        })
        .collect();
        let json = format!(r#"{{"heroStats":[{}]}}"#, entries.join(","));

        let map = parse_bracket_stats(&json).expect("should parse");
        let s = map.get("HERO_S").unwrap();
        assert_eq!(s.tier, 1);
        assert_eq!(s.tier_letter(), 'S');
        assert!((s.top4_rate - 68.0).abs() < 0.01);
        assert!((s.win_rate_1st - 22.0).abs() < 0.01);
        assert!((s.pick_rate - 50.0).abs() < 0.01);

        let d = map.get("HERO_D").unwrap();
        assert_eq!(d.tier, 5);
        assert_eq!(d.tier_letter(), 'D');
    }

    #[test]
    fn high_mmr_comparison_contrasts_all_and_high() {
        let mut multi = HeroMultiMmrStats::default();
        multi.brackets.insert(
            MmrBracket::All,
            HeroBracketStat {
                tier: 4,
                avg_placement: 4.30,
                top4_rate: 45.0,
                win_rate_1st: 9.0,
                pick_rate: 30.0,
                data_points: 500,
            },
        );
        multi.brackets.insert(
            MmrBracket::Top10,
            HeroBracketStat {
                tier: 1,
                avg_placement: 3.65,
                top4_rate: 62.0,
                win_rate_1st: 18.0,
                pick_rate: 72.0,
                data_points: 60,
            },
        );

        let (cmp_b, cmp_s) = multi.comparison_for(MmrBracket::All).unwrap();
        assert_eq!(cmp_b, MmrBracket::Top10);
        assert_eq!(cmp_s.tier_letter(), 'S');

        let (cmp_b2, cmp_s2) = multi.comparison_for(MmrBracket::Top10).unwrap();
        assert_eq!(cmp_b2, MmrBracket::All);
        assert_eq!(cmp_s2.tier_letter(), 'C');
    }
}
