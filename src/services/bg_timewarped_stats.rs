//! Live Battlegrounds Timewarped Tavern card statistics and tier list.
//!
//! Fetches current-patch card performance from Firestone's public static S3 feed
//! (`static.zerotoheroes.com/api/bgs/card-stats/`), covering All MMR (`mmr-100`),
//! Top 25% (`mmr-25`), and Top 10% (`mmr-10`) lobbies.
//!
//! Data is cached on disk (`~/.cache/battlegrounds-tracker/`) with a 2-hour TTL
//! and prefetched automatically at startup alongside [`crate::services::bg_hero_stats`].

use std::collections::HashMap;
use std::env;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{Duration, SystemTime};

use serde::Deserialize;
use tracing::{debug, info, warn};

use crate::services::bg_hero_stats::MmrBracket;

const CARD_STATS_BASE_URL: &str = "https://static.zerotoheroes.com/api/bgs/card-stats";
const CACHE_TTL: Duration = Duration::from_secs(2 * 3600);

/// Brackets fetched for Battlegrounds card stats (All MMR + High MMR tiers).
const FETCH_BRACKETS: &[MmrBracket] = &[MmrBracket::All, MmrBracket::Top25, MmrBracket::Top10];

/// Computed performance statistics for a single Timewarped card in one MMR bracket.
#[derive(Debug, Clone, PartialEq)]
pub struct TimewarpedCardStat {
    /// Tier ranking (`1 = S`, `2 = A`, `3 = B`, `4 = C`, `5 = D`).
    pub tier: i32,
    /// Mean final placement when this card is picked (`1.0`..`8.0`; lower is better).
    pub avg_placement: f64,
    /// Placement impact vs. games reaching the same turn without this card
    /// (`avg_placement - avg_placement_other`; negative is better).
    pub impact: f64,
    /// Number of recorded plays in this bracket.
    pub data_points: u32,
}

impl TimewarpedCardStat {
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

    /// True when the sample size is small (`< 25` games).
    #[must_use]
    pub const fn is_low_sample(&self) -> bool {
        self.data_points < 25
    }
}

/// Multi-MMR statistics bundle for one Timewarped card.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TimewarpedMultiMmrStats {
    pub brackets: HashMap<MmrBracket, TimewarpedCardStat>,
}

impl TimewarpedMultiMmrStats {
    /// Look up stats for the requested bracket.
    ///
    /// For High MMR (`Top10`/`Top25`), prefers `Top25` when `Top10` has a tiny
    /// sample (`< 15` plays) so fresh patches still show reliable numbers, and
    /// falls back to `All` if no high-MMR sample exists yet.
    #[must_use]
    pub fn get(&self, bracket: MmrBracket) -> Option<&TimewarpedCardStat> {
        match bracket {
            MmrBracket::All => self.brackets.get(&MmrBracket::All),
            MmrBracket::Top10 | MmrBracket::Top1 => self
                .brackets
                .get(&MmrBracket::Top10)
                .filter(|s| s.data_points >= 15)
                .or_else(|| self.brackets.get(&MmrBracket::Top25))
                .or_else(|| self.brackets.get(&MmrBracket::Top10))
                .or_else(|| self.brackets.get(&MmrBracket::All)),
            MmrBracket::Top25 => self
                .brackets
                .get(&MmrBracket::Top25)
                .or_else(|| self.brackets.get(&MmrBracket::All)),
        }
    }
}

/// Normalize a Battlegrounds card ID (strip golden `_G` suffix).
#[must_use]
pub fn normalize_card_id(card_id: &str) -> &str {
    card_id.strip_suffix("_G").unwrap_or(card_id)
}

/// Heuristic identifying Timewarped Tavern cards in the BG card stats feed so
/// S/A/B/C/D tier thresholds are calibrated against the Timewarped pool itself.
#[must_use]
pub fn is_timewarped_card_id(card_id: &str) -> bool {
    card_id.starts_with("BG")
        && (card_id.contains("_Giant_")
            || card_id.contains("_Treasure_")
            || card_id.contains("_HeroPowerSpell_")
            || card_id.contains("_PreMadeChamp_")
            || card_id.contains("_Timewarp"))
}

// =============================================================================
// Firestone JSON Schema
// =============================================================================

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCardStatsResponse {
    #[serde(default)]
    card_stats: Vec<RawCardStat>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCardStat {
    card_id: String,
    #[serde(default)]
    total_played: u32,
    #[serde(default)]
    average_placement: Option<f64>,
    #[serde(default)]
    average_placement_other: Option<f64>,
}

/// Parse a Firestone `card-stats/.../overview-from-hourly.gz.json` payload into
/// a map of normalized `card_id -> TimewarpedCardStat`.
///
/// Computes mean and standard deviation over Timewarped cards (impact score =
/// `avg_placement - avg_placement_other`) so S/A/B/C/D tiers cleanly reflect
/// relative Timewarped pick strength.
pub fn parse_card_stats(json: &str) -> Option<HashMap<String, TimewarpedCardStat>> {
    let parsed: RawCardStatsResponse = serde_json::from_str(json).ok()?;
    if parsed.card_stats.is_empty() {
        return None;
    }

    // Collect valid (card_id, avg, impact, total_played) entries
    let mut entries: Vec<(String, f64, f64, u32)> = Vec::with_capacity(parsed.card_stats.len());
    for c in parsed.card_stats {
        let Some(avg) = c.average_placement else {
            continue;
        };
        if c.total_played == 0 || !avg.is_finite() || avg <= 0.0 {
            continue;
        }
        let other = c
            .average_placement_other
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(4.15);
        let impact = avg - other;
        entries.push((
            normalize_card_id(&c.card_id).to_string(),
            avg,
            impact,
            c.total_played,
        ));
    }
    if entries.is_empty() {
        return None;
    }

    // Calibrate tier distribution on well-sampled Timewarped cards first; fall back to all cards.
    let mut baseline: Vec<f64> = entries
        .iter()
        .filter(|(id, _, _, n)| is_timewarped_card_id(id) && *n >= 20)
        .map(|(_, _, impact, _)| *impact)
        .collect();
    if baseline.len() < 10 {
        baseline = entries
            .iter()
            .filter(|(id, _, _, _)| is_timewarped_card_id(id))
            .map(|(_, _, impact, _)| *impact)
            .collect();
    }
    if baseline.len() < 5 {
        baseline = entries.iter().map(|(_, _, impact, _)| *impact).collect();
    }

    let n = baseline.len() as f64;
    let mean = baseline.iter().sum::<f64>() / n;
    let variance = baseline.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n;
    let sd = variance.sqrt().max(0.10);

    let mut out = HashMap::with_capacity(entries.len());
    for (id, avg, impact, data_points) in entries {
        // Lower impact (more negative) = stronger card = higher tier
        let tier = if impact <= mean - 1.25 * sd {
            1 // S
        } else if impact <= mean - 0.45 * sd {
            2 // A
        } else if impact <= mean + 0.40 * sd {
            3 // B
        } else if impact <= mean + 1.10 * sd {
            4 // C
        } else {
            5 // D
        };

        out.insert(
            id,
            TimewarpedCardStat {
                tier,
                avg_placement: avg,
                impact,
                data_points,
            },
        );
    }

    (!out.is_empty()).then_some(out)
}

// =============================================================================
// Cached Async Service
// =============================================================================

#[derive(Debug, Default)]
struct CardStatsStore {
    by_bracket: HashMap<MmrBracket, HashMap<String, TimewarpedCardStat>>,
    last_loaded: Option<SystemTime>,
    revision: u64,
}

/// Shared service caching Battlegrounds Timewarped card tier stats.
#[derive(Clone, Default)]
pub struct BgTimewarpedStatsService {
    store: Arc<RwLock<CardStatsStore>>,
}

impl BgTimewarpedStatsService {
    /// Process-wide singleton seeded from disk cache and prefetched at startup.
    #[must_use]
    pub fn global() -> &'static Self {
        static INSTANCE: OnceLock<BgTimewarpedStatsService> = OnceLock::new();
        INSTANCE.get_or_init(Self::new)
    }

    /// Create a new service, immediately seeding from any warm disk cache.
    #[must_use]
    pub fn new() -> Self {
        let svc = Self::default();
        svc.load_from_disk_cache();
        svc
    }

    /// Monotonically increasing counter bumped whenever fresh stats are loaded.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.store.read().map(|s| s.revision).unwrap_or(0)
    }

    fn cache_dir() -> Option<PathBuf> {
        env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
            .map(|base| base.join("battlegrounds-tracker"))
    }

    fn bracket_cache_path(bracket: MmrBracket) -> Option<PathBuf> {
        Self::cache_dir().map(|d| d.join(format!("bg-card-stats-mmr-{}.json", bracket.percentile())))
    }

    fn is_fresh(path: &PathBuf) -> bool {
        std::fs::metadata(path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age < CACHE_TTL)
    }

    fn load_from_disk_cache(&self) {
        let Ok(mut store) = self.store.write() else {
            return;
        };
        let mut loaded = 0usize;
        for &bracket in FETCH_BRACKETS {
            if let Some(p) = Self::bracket_cache_path(bracket)
                && let Ok(txt) = std::fs::read_to_string(&p)
                && let Some(parsed) = parse_card_stats(&txt)
            {
                store.by_bracket.insert(bracket, parsed);
                loaded += 1;
            }
        }
        if loaded > 0 {
            store.revision = store.revision.wrapping_add(1);
        }
    }

    /// Prefetch (or refresh when stale / after a new patch) card stats for
    /// All MMR, Top 25%, and Top 10% concurrently.
    pub async fn ensure_loaded(&self, force: bool) {
        if !force {
            let needs_fetch = {
                let Ok(store) = self.store.read() else {
                    return;
                };
                let missing = store.by_bracket.len() < FETCH_BRACKETS.len();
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
            .timeout(Duration::from_secs(10))
            .user_agent("PenguinStone-TimewarpedStats")
            .build()
        else {
            return;
        };

        let u_all = format!("{CARD_STATS_BASE_URL}/mmr-100/last-patch/overview-from-hourly.gz.json");
        let u_25 = format!("{CARD_STATS_BASE_URL}/mmr-25/last-patch/overview-from-hourly.gz.json");
        let u_10 = format!("{CARD_STATS_BASE_URL}/mmr-10/last-patch/overview-from-hourly.gz.json");

        let (r_all, r_25, r_10) = tokio::join!(
            fetch_text(&client, &u_all),
            fetch_text(&client, &u_25),
            fetch_text(&client, &u_10),
        );

        if let Some(dir) = Self::cache_dir() {
            let _ = std::fs::create_dir_all(&dir);
        }

        let mut loaded_count = 0usize;
        if let Ok(mut store) = self.store.write() {
            for (bracket, res) in [
                (MmrBracket::All, r_all),
                (MmrBracket::Top25, r_25),
                (MmrBracket::Top10, r_10),
            ] {
                if let Some(txt) = res
                    && let Some(parsed) = parse_card_stats(&txt)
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
                store.revision = store.revision.wrapping_add(1);
                info!("Loaded BG Timewarped card stats for {loaded_count}/3 MMR brackets");
            } else {
                warn!("Could not refresh BG Timewarped card stats (using disk cache if present)");
            }
        }
    }

    /// Look up multi-MMR stats for a Timewarped card ID.
    #[must_use]
    pub fn lookup(&self, card_id: &str) -> Option<TimewarpedMultiMmrStats> {
        let key = normalize_card_id(card_id);
        let Ok(store) = self.store.read() else {
            return None;
        };
        let mut brackets = HashMap::new();
        for (&bracket, map) in &store.by_bracket {
            if let Some(stat) = map.get(key) {
                brackets.insert(bracket, stat.clone());
            }
        }
        if brackets.is_empty() {
            return None;
        }
        Some(TimewarpedMultiMmrStats { brackets })
    }
}

async fn fetch_text(client: &reqwest::Client, url: &str) -> Option<String> {
    let resp = match client.get(url).send().await {
        Ok(r) => r,
        Err(e) => {
            debug!("BG Timewarped stats fetch failed for {url}: {e}");
            return None;
        }
    };
    if !resp.status().is_success() {
        debug!("BG Timewarped stats HTTP {} for {url}", resp.status());
        return None;
    }
    resp.text().await.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_timewarped_card_ids() {
        assert!(is_timewarped_card_id("BG37_Giant_895"));
        assert!(is_timewarped_card_id("BG34_Treasure_917"));
        assert!(is_timewarped_card_id("BG37_HeroPowerSpell_005"));
        assert!(is_timewarped_card_id("BG34_PreMadeChamp_067"));
        assert!(!is_timewarped_card_id("BGS_001"));
    }

    #[test]
    fn parses_timewarped_stats_and_assigns_tiers() {
        let rows: Vec<String> = [
            ("BG37_Giant_001", 3.45, 4.10, 200),
            ("BG37_Giant_002", 3.78, 4.10, 200),
            ("BG37_Giant_003", 3.98, 4.10, 200),
            ("BG37_Giant_004", 4.05, 4.10, 200),
            ("BG37_Giant_005", 4.10, 4.10, 200),
            ("BG37_Giant_006", 4.15, 4.10, 200),
            ("BG37_Giant_007", 4.20, 4.10, 200),
            ("BG37_Giant_008", 4.35, 4.10, 200),
            ("BG37_Giant_009", 4.50, 4.10, 200),
            ("BG37_Giant_010", 4.85, 4.10, 200),
        ]
        .iter()
        .map(|(id, avg, other, n)| {
            format!(
                r#"{{"cardId":"{id}","totalPlayed":{n},"averagePlacement":{avg},"averagePlacementOther":{other}}}"#
            )
        })
        .collect();
        let json = format!(r#"{{"cardStats":[{}]}}"#, rows.join(","));

        let map = parse_card_stats(&json).expect("should parse");
        let s = map.get("BG37_Giant_001").unwrap();
        assert_eq!(s.tier, 1);
        assert_eq!(s.tier_letter(), 'S');
        assert!((s.impact - (-0.65)).abs() < 0.01);

        let d = map.get("BG37_Giant_010").unwrap();
        assert_eq!(d.tier, 5);
        assert_eq!(d.tier_letter(), 'D');
        assert!((d.impact - 0.75).abs() < 0.01);
    }

    #[test]
    fn high_mmr_falls_back_to_top25_on_small_top10_sample() {
        let mut multi = TimewarpedMultiMmrStats::default();
        multi.brackets.insert(
            MmrBracket::Top10,
            TimewarpedCardStat {
                tier: 1,
                avg_placement: 3.1,
                impact: -0.9,
                data_points: 4,
            },
        );
        multi.brackets.insert(
            MmrBracket::Top25,
            TimewarpedCardStat {
                tier: 2,
                avg_placement: 3.8,
                impact: -0.3,
                data_points: 120,
            },
        );
        let picked = multi.get(MmrBracket::Top10).unwrap();
        assert_eq!(picked.data_points, 120);
        assert_eq!(picked.tier_letter(), 'A');
    }
}
