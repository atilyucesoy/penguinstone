//! Battlegrounds leaderboard lookup (MMR display).
//!
//! Blizzard's public leaderboard only lists Battlegrounds players at
//! 8000+ rating, which is why HDT's MMR addon only shows ratings for
//! those players. The whole list is small (a few hundred names per
//! region), so we download all of it and keep it in memory.
//!
//! Names come from OCR of the in-game hover tooltip, so lookups are
//! tolerant of the usual OCR confusions (I/l/1, O/0, stray punctuation)
//! and of one wrong character in longer names.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use tracing::{debug, info, warn};

/// Leaderboard API endpoint (public, no auth).
const API_URL: &str = "https://hearthstone.blizzard.com/en-us/api/community/leaderboardsData";

/// Regions with their own Battlegrounds leaderboard.
pub const ALL_REGIONS: [&str; 3] = ["EU", "US", "AP"];

/// How long a downloaded leaderboard stays fresh (in memory and on disk).
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(30 * 60);

/// Maximum concurrent leaderboard page requests during a cold fetch.
const MAX_CONCURRENT_PAGES: usize = 6;

/// Safety cap on pages per region (25 rows per page).
const MAX_PAGES: u32 = 200;

/// One player on the leaderboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaderboardEntry {
    /// Display name as Blizzard lists it (BattleTag without the #number).
    pub name: String,
    /// Battlegrounds rating (MMR).
    pub rating: u32,
    /// Rank in its region.
    pub rank: u32,
    /// Region code ("EU", "US", "AP").
    pub region: String,
}

/// Result of a name lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupResult {
    pub entry: LeaderboardEntry,
    /// True when the match needed OCR-tolerant fuzzy matching.
    pub fuzzy: bool,
}

#[derive(Debug, Deserialize)]
struct ApiResponse {
    leaderboard: ApiLeaderboard,
}

#[derive(Debug, Deserialize)]
struct ApiLeaderboard {
    rows: Vec<ApiRow>,
    pagination: Option<ApiPagination>,
}

#[derive(Debug, Deserialize)]
struct ApiRow {
    rank: u32,
    accountid: String,
    rating: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiPagination {
    total_pages: u32,
}

/// In-memory copy of the leaderboards with an OCR-tolerant index.
#[derive(Debug, Default)]
pub struct Leaderboard {
    /// Region priority: earlier regions win ties.
    regions: Vec<String>,
    entries: Vec<LeaderboardEntry>,
    /// Exact (case-folded) name -> entry indices.
    exact: HashMap<String, Vec<usize>>,
    /// OCR-folded name -> entry indices.
    folded: HashMap<String, Vec<usize>>,
    fetched_at: Option<Instant>,
}

impl Leaderboard {
    /// Builds a leaderboard from entries; `regions` sets tie-break priority.
    pub fn from_entries(regions: &[String], entries: Vec<LeaderboardEntry>) -> Self {
        let mut lb = Self {
            regions: regions.to_vec(),
            entries,
            ..Default::default()
        };
        for (i, e) in lb.entries.iter().enumerate() {
            lb.exact.entry(exact_key(&e.name)).or_default().push(i);
            lb.folded.entry(ocr_fold(&e.name)).or_default().push(i);
        }
        lb.fetched_at = Some(Instant::now());
        lb
    }

    /// Number of players loaded.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when nothing is loaded.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// True when the data is missing or older than [`REFRESH_INTERVAL`].
    pub fn is_stale(&self) -> bool {
        self.fetched_at.is_none_or(|t| t.elapsed() > REFRESH_INTERVAL)
    }

    /// Looks up an OCR'd tooltip name. Returns `None` for players below
    /// 8000 (not on the leaderboard) or when the match would be ambiguous.
    pub fn lookup(&self, ocr_name: &str) -> Option<LookupResult> {
        let cleaned = clean_ocr_name(ocr_name);
        if cleaned.chars().count() < 2 {
            return None;
        }

        if let Some(idx) = self.exact.get(&exact_key(&cleaned)) {
            return self.pick(idx).map(|entry| LookupResult { entry, fuzzy: false });
        }

        let folded = ocr_fold(&cleaned);
        if let Some(idx) = self.folded.get(&folded) {
            return self.pick(idx).map(|entry| LookupResult { entry, fuzzy: true });
        }

        // One edit away, only for names long enough that this is unlikely
        // to hit a different real player; must be unique.
        if folded.chars().count() >= 6 {
            let hits: Vec<usize> = self
                .folded
                .iter()
                .filter(|(k, _)| edit_distance_le1(k, &folded))
                .flat_map(|(_, v)| v.iter().copied())
                .collect();
            let distinct: std::collections::HashSet<String> =
                hits.iter().map(|&i| ocr_fold(&self.entries[i].name)).collect();
            if distinct.len() == 1 {
                return self.pick(&hits).map(|entry| LookupResult { entry, fuzzy: true });
            }
        }
        None
    }

    /// Chooses among same-name entries by region priority, then rating.
    fn pick(&self, idx: &[usize]) -> Option<LeaderboardEntry> {
        idx.iter()
            .map(|&i| &self.entries[i])
            .min_by_key(|e| {
                let prio = self
                    .regions
                    .iter()
                    .position(|r| r.eq_ignore_ascii_case(&e.region))
                    .unwrap_or(usize::MAX);
                (prio, std::cmp::Reverse(e.rating))
            })
            .cloned()
    }

    /// Downloads all requested regions (or loads from disk cache if fresh).
    /// Regions that fail are skipped with a warning; errors only when nothing
    /// could be loaded.
    pub async fn fetch(client: &reqwest::Client, regions: &[String]) -> anyhow::Result<Self> {
        if let Some(cached) = load_cached_leaderboard(regions) {
            info!(
                "Leaderboard loaded from disk cache ({} players at 8000+)",
                cached.len()
            );
            return Ok(cached);
        }

        let mut all = Vec::new();
        for region in regions {
            match fetch_region(client, region).await {
                Ok(rows) => {
                    info!("Leaderboard {}: {} players at 8000+", region, rows.len());
                    all.extend(rows);
                }
                Err(e) => warn!("Leaderboard {} fetch failed: {:#}", region, e),
            }
        }
        if all.is_empty() {
            anyhow::bail!("no leaderboard data could be downloaded");
        }
        save_cached_leaderboard(regions, &all);
        Ok(Self::from_entries(regions, all))
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct CachedLeaderboard {
    fetched_at_epoch: u64,
    regions: Vec<String>,
    entries: Vec<LeaderboardEntry>,
}

fn cache_path() -> Option<PathBuf> {
    let dir = directories::ProjectDirs::from("net", "hsreplay", "battlegrounds-tracker")
        .map(|d| d.cache_dir().to_path_buf())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(".cache/battlegrounds-tracker"))
        })?;
    Some(dir.join("leaderboard.json"))
}

fn epoch_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn load_cached_leaderboard(regions: &[String]) -> Option<Leaderboard> {
    let path = cache_path()?;
    let text = std::fs::read_to_string(path).ok()?;
    let cached: CachedLeaderboard = serde_json::from_str(&text).ok()?;
    if cached.regions != regions || cached.entries.is_empty() {
        return None;
    }
    let age = epoch_now().saturating_sub(cached.fetched_at_epoch);
    if age > REFRESH_INTERVAL.as_secs() {
        return None;
    }
    Some(Leaderboard::from_entries(regions, cached.entries))
}

fn save_cached_leaderboard(regions: &[String], entries: &[LeaderboardEntry]) {
    let Some(path) = cache_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let payload = CachedLeaderboard {
        fetched_at_epoch: epoch_now(),
        regions: regions.to_vec(),
        entries: entries.to_vec(),
    };
    if let Ok(json) = serde_json::to_string(&payload) {
        let _ = std::fs::write(path, json);
    }
}

async fn fetch_page(
    client: &reqwest::Client,
    region: &str,
    page: u32,
) -> anyhow::Result<ApiResponse> {
    Ok(client
        .get(API_URL)
        .query(&[
            ("region", region),
            ("leaderboardId", "battlegrounds"),
            ("page", &page.to_string()),
        ])
        .timeout(Duration::from_secs(15))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}

async fn fetch_region(
    client: &reqwest::Client,
    region: &str,
) -> anyhow::Result<Vec<LeaderboardEntry>> {
    let first = fetch_page(client, region, 1).await?;
    let total_pages = first
        .leaderboard
        .pagination
        .map(|p| p.total_pages)
        .unwrap_or(1)
        .min(MAX_PAGES);

    let mut out: Vec<LeaderboardEntry> = first
        .leaderboard
        .rows
        .into_iter()
        .map(|r| LeaderboardEntry {
            name: r.accountid,
            rating: r.rating,
            rank: r.rank,
            region: region.to_string(),
        })
        .collect();
    debug!("Leaderboard {} page 1/{}", region, total_pages);

    if total_pages <= 1 {
        return Ok(out);
    }

    let sem = Arc::new(Semaphore::new(MAX_CONCURRENT_PAGES));
    let mut set = tokio::task::JoinSet::new();
    for page in 2..=total_pages {
        let client = client.clone();
        let reg = region.to_string();
        let sem = Arc::clone(&sem);
        set.spawn(async move {
            let _permit = sem.acquire_owned().await.ok();
            let resp = fetch_page(&client, &reg, page).await?;
            Ok::<(u32, Vec<LeaderboardEntry>), anyhow::Error>((
                page,
                resp.leaderboard
                    .rows
                    .into_iter()
                    .map(|r| LeaderboardEntry {
                        name: r.accountid,
                        rating: r.rating,
                        rank: r.rank,
                        region: reg.clone(),
                    })
                    .collect(),
            ))
        });
    }

    let mut pages = Vec::new();
    while let Some(res) = set.join_next().await {
        match res {
            Ok(Ok((page, rows))) => pages.push((page, rows)),
            Ok(Err(e)) => debug!("Leaderboard {} page error: {:#}", region, e),
            Err(e) => debug!("Leaderboard {} task join error: {:#}", region, e),
        }
    }
    pages.sort_by_key(|(p, _)| *p);
    for (_, rows) in pages {
        out.extend(rows);
    }
    Ok(out)
}

/// Strips what OCR adds around a tooltip name: quotes, stray marks,
/// a trailing `#1234`, surrounding whitespace.
pub fn clean_ocr_name(raw: &str) -> String {
    let s = raw.trim();
    let s = s.split('#').next().unwrap_or(s);
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn exact_key(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Folds characters OCR commonly confuses onto one symbol, so
/// "HeIIKaiser", "HellKaiser" and "He11Kaiser" share a key.
pub fn ocr_fold(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'i' | 'l' | '1' | '|' | 'í' | 'ì' => 'l',
            'o' | '0' | 'о' => 'o', // includes Cyrillic о
            'а' => 'a',             // Cyrillic а
            'е' => 'e',             // Cyrillic е
            'с' => 'c',             // Cyrillic с
            'р' => 'p',             // Cyrillic р
            'х' => 'x',             // Cyrillic х
            'у' => 'y',             // Cyrillic у
            '5' => 's',
            other => other,
        })
        .collect()
}

/// True when `a` and `b` differ by at most one insertion, deletion or
/// substitution.
fn edit_distance_le1(a: &str, b: &str) -> bool {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (la, lb) = (a.len(), b.len());
    if la.abs_diff(lb) > 1 {
        return false;
    }
    let (mut i, mut j, mut edits) = (0, 0, 0);
    while i < la && j < lb {
        if a[i] == b[j] {
            i += 1;
            j += 1;
            continue;
        }
        edits += 1;
        if edits > 1 {
            return false;
        }
        match la.cmp(&lb) {
            std::cmp::Ordering::Greater => i += 1,
            std::cmp::Ordering::Less => j += 1,
            std::cmp::Ordering::Equal => {
                i += 1;
                j += 1;
            }
        }
    }
    edits + (la - i) + (lb - j) <= 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, rating: u32, region: &str) -> LeaderboardEntry {
        LeaderboardEntry {
            name: name.into(),
            rating,
            rank: 1,
            region: region.into(),
        }
    }

    fn sample() -> Leaderboard {
        let regions: Vec<String> = ["EU", "US", "AP"].iter().map(|s| s.to_string()).collect();
        Leaderboard::from_entries(
            &regions,
            vec![
                e("Леший", 17526, "EU"),
                e("Mathrais", 17120, "EU"),
                e("HeIIKaiser", 9001, "EU"),
                e("SuperJJ", 13752, "EU"),
                e("SuperJJ", 12000, "US"),
                e("Dejlity", 8001, "EU"),
                e("Bananabg", 13768, "EU"),
                e("Bananabf", 9000, "EU"),
            ],
        )
    }

    #[test]
    fn exact_case_insensitive() {
        let r = sample().lookup("mathrais").unwrap();
        assert_eq!(r.entry.rating, 17120);
        assert!(!r.fuzzy);
    }

    #[test]
    fn cyrillic_exact() {
        assert_eq!(sample().lookup("Леший").unwrap().entry.rating, 17526);
    }

    #[test]
    fn ocr_quote_and_il_confusion() {
        let r = sample().lookup("‘HellKaiser").unwrap();
        assert_eq!(r.entry.name, "HeIIKaiser");
        assert!(r.fuzzy);
    }

    #[test]
    fn region_priority_breaks_ties() {
        assert_eq!(sample().lookup("SuperJJ").unwrap().entry.region, "EU");
    }

    #[test]
    fn one_edit_fuzzy() {
        assert_eq!(sample().lookup("Dejlitv").unwrap().entry.rating, 8001);
    }

    #[test]
    fn ambiguous_one_edit_rejected() {
        // "Bananabh" is one edit from both Bananabg and Bananabf.
        assert!(sample().lookup("Bananabh").is_none());
    }

    #[test]
    fn unknown_or_short_is_none() {
        let lb = sample();
        assert!(lb.lookup("SomeoneAt6000").is_none());
        assert!(lb.lookup("x").is_none());
    }

    #[test]
    fn battletag_suffix_stripped() {
        assert_eq!(clean_ocr_name(" Mathrais#2455 "), "Mathrais");
    }

    #[test]
    fn edit_distance() {
        assert!(edit_distance_le1("abc", "abc"));
        assert!(edit_distance_le1("abc", "abd"));
        assert!(edit_distance_le1("abc", "ab"));
        assert!(edit_distance_le1("abc", "xabc"));
        assert!(!edit_distance_le1("abc", "axd"));
        assert!(!edit_distance_le1("abc", "a"));
    }

    /// Hits the real API; run with `cargo test -- --ignored live_fetch`.
    #[tokio::test]
    #[ignore]
    async fn live_fetch() {
        let client = reqwest::Client::new();
        let regions = vec!["EU".to_string()];
        let lb = Leaderboard::fetch(&client, &regions).await.unwrap();
        assert!(lb.len() > 10);
        assert!(lb.entries.iter().all(|e| e.rating >= 8000));
    }
}
