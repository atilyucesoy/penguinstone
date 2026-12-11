//! HSMonk (`hsmonk.com`) live mulligan winrate integration.
//!
//! Fetches public Standard (`/meta`) and Wild (`/meta/wild`) archetype pages,
//! extracts the embedded per-opponent-class mulligan dataset (`mulliganWr`,
//! `keep`, matchup baseline `base`, `mulliganN`, `drawnWr`, `verdict`), caches
//! parsed JSON under `~/.cache/battlegrounds-tracker/hsmonk/` (6-hour TTL),
//! and matches the player's active deckstring against class archetypes by card
//! overlap.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lazy_static::lazy_static;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::constructed::deckstring::{DeckFormat, decode_deckstring};

const STANDARD_META_URL: &str = "https://hsmonk.com/meta";
const WILD_META_URL: &str = "https://hsmonk.com/meta/wild";
const USER_AGENT: &str = "PenguinStone/0.1 (+https://github.com/penguinstone)";
const CACHE_TTL_SECS: u64 = 6 * 3600;
pub const MIN_MATCHUP_SAMPLE_SIZE: i32 = 100;

lazy_static! {
    static ref INDEX_PAIR_RE: Regex =
        Regex::new(r#""li","([a-z-]+):([a-z0-9-]+)""#).expect("valid hsmonk index regex");
    static ref DECK_CODE_RE: Regex =
        Regex::new(r"AAE[A-Za-z0-9+/=]{20,}").expect("valid deck code regex");
    static ref TITLE_RE: Regex =
        Regex::new(r"(?is)<title>(.*?)</title>").expect("valid html title regex");
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArchetypeIndexEntry {
    pub class_key: String,
    pub slug: String,
    pub is_wild: bool,
}

impl ArchetypeIndexEntry {
    #[must_use]
    pub fn url(&self) -> String {
        if self.is_wild {
            format!("https://hsmonk.com/meta/wild/{}", self.slug)
        } else {
            format!("https://hsmonk.com/meta/{}", self.slug)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MetaIndexCache {
    fetched_unix: u64,
    is_wild: bool,
    entries: Vec<ArchetypeIndexEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MulliganCardInfo {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub cost: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MulliganCardRow {
    #[serde(default)]
    pub card: MulliganCardInfo,
    #[serde(default)]
    pub verdict: Option<String>,
    #[serde(default)]
    pub keep: Option<f64>,
    #[serde(default, rename = "mulliganWr")]
    pub mulligan_wr: Option<f64>,
    #[serde(default, rename = "mulliganN")]
    pub mulligan_n: i32,
    #[serde(default, rename = "drawnWr")]
    pub drawn_wr: Option<f64>,
    #[serde(default, rename = "drawnN")]
    pub drawn_n: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MulliganTab {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub label: String,
    #[serde(default, rename = "cls")]
    pub class_name: Option<String>,
    #[serde(default, rename = "base")]
    pub base_wr: f64,
    #[serde(default)]
    pub rows: Vec<MulliganCardRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ArchetypeData {
    pub fetched_unix: u64,
    pub slug: String,
    pub display_name: String,
    pub class_key: String,
    pub is_wild: bool,
    #[serde(default)]
    pub deck_codes: Vec<String>,
    #[serde(default)]
    pub tabs: Vec<MulliganTab>,
}

impl ArchetypeData {
    #[must_use]
    pub fn tab(&self, key: &str) -> Option<&MulliganTab> {
        let want = key.trim().to_ascii_uppercase();
        self.tabs
            .iter()
            .find(|t| t.key.eq_ignore_ascii_case(&want))
    }

    #[must_use]
    pub fn card_row(&self, tab_key: &str, card_id: &str) -> Option<&MulliganCardRow> {
        let tab = self.tab(tab_key)?;
        tab.rows
            .iter()
            .find(|r| r.card.id.eq_ignore_ascii_case(card_id))
    }
}

#[derive(Debug, Clone)]
pub struct ArchetypeMatch {
    pub archetype: ArchetypeData,
    /// Similarity score in `0.0..=1.0`.
    pub score: f64,
    pub matched_cards: u32,
    pub total_cards: u32,
}

/// UI-ready mulligan statistics for one offered opening-hand card.
#[derive(Debug, Clone, Default)]
pub struct MulliganCardDisplay {
    pub entity_id: i32,
    pub card_id: String,
    pub name: String,
    pub verdict: String, // "keep", "depends", "toss", or ""
    /// Opening hand winrate in percent (e.g. `62.5`), if available.
    pub mulligan_wr_pct: Option<f64>,
    /// Impact on winrate when kept vs. matchup baseline (percentage points, e.g. `+11.6`).
    pub impact_pct: Option<f64>,
    /// Keep percentage (`0.0..=100.0`).
    pub kept_pct: Option<f64>,
    /// Sample size for this card in this matchup/tab.
    pub sample_size: i32,
    /// Drawn winrate in percent (e.g. `56.5`).
    pub drawn_wr_pct: Option<f64>,
    /// True if matchup mode was requested but fell back to `ALL` due to low sample size.
    pub fell_back_to_all: bool,
}

/// Complete mulligan overlay payload embedded in [`crate::constructed::ConstructedSnapshot`].
#[derive(Debug, Clone, Default)]
pub struct MulliganOverlayData {
    /// True only while the local player is actively choosing mulligan cards (`MULLIGAN_STATE=INPUT`).
    pub active: bool,
    pub fetching: bool,
    pub status: Option<String>,
    pub archetype_name: String,
    pub match_pct: u32,
    pub candidate_count: usize,
    pub selected_candidate: usize,
    pub opponent_class_key: String,
    pub opponent_class_display: String,
    pub use_matchup_mode: bool,
    pub has_opponent_tab: bool,
    /// Matchup baseline winrate in percent (e.g. `50.9`).
    pub base_wr_pct: Option<f64>,
    /// Ordered left-to-right opening cards (excluding The Coin).
    pub cards: Vec<MulliganCardDisplay>,
}

/// Normalize a Hearthstone class name (`"DEATHKNIGHT"`, `"Demon Hunter"`, `"dh"`)
/// into HSMonk's lowercase class key (`"deathknight"`, `"demonhunter"`, ...).
#[must_use]
pub fn normalize_class_key(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    match cleaned.as_str() {
        "dk" | "deathknight" => "deathknight".to_string(),
        "dh" | "demonhunter" => "demonhunter".to_string(),
        other => other.to_string(),
    }
}

/// Normalize a Hearthstone class name into HSMonk's uppercase mulligan tab key (`"DEMONHUNTER"`, `"SHAMAN"`, ...).
#[must_use]
pub fn normalize_tab_key(raw: &str) -> String {
    normalize_class_key(raw).to_ascii_uppercase()
}

/// Extract and concatenate all Next.js App Router `self.__next_f.push([1,"..."])` string chunks.
#[must_use]
pub fn extract_rsc_stream(html: &str) -> String {
    const PREFIX: &str = r#"self.__next_f.push([1,""#;
    let bytes = html.as_bytes();
    let mut out = String::with_capacity(html.len() / 2);
    let mut search_pos = 0usize;

    while search_pos < html.len() {
        let Some(rel) = html[search_pos..].find(PREFIX) else {
            break;
        };
        let quote_start = search_pos + rel + PREFIX.len() - 1;
        let mut i = quote_start + 1;
        let mut escaped = false;
        let mut quote_end = None;

        while i < bytes.len() {
            let b = bytes[i];
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                quote_end = Some(i);
                break;
            }
            i += 1;
        }

        let Some(end) = quote_end else {
            break;
        };

        let literal = &html[quote_start..=end];
        if let Ok(decoded) = serde_json::from_str::<String>(literal) {
            out.push_str(&decoded);
        }
        search_pos = end + 1;
    }

    out
}

/// Parse HSMonk `/meta` or `/meta/wild` HTML into `(class_key, slug)` entries.
#[must_use]
pub fn parse_meta_index(html: &str, is_wild: bool) -> Vec<ArchetypeIndexEntry> {
    let stream = extract_rsc_stream(html);
    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for caps in INDEX_PAIR_RE.captures_iter(&stream) {
        let class_key = normalize_class_key(&caps[1]);
        let slug = caps[2].trim().to_ascii_lowercase();
        if class_key.is_empty() || slug.is_empty() || slug == "wild" {
            continue;
        }
        let key = format!("{class_key}:{slug}");
        if seen.insert(key) {
            out.push(ArchetypeIndexEntry {
                class_key,
                slug,
                is_wild,
            });
        }
    }

    out
}

#[derive(Deserialize)]
struct TabsWrapper {
    tabs: Vec<MulliganTab>,
}

/// Parse an HSMonk archetype page (`/meta/<slug>` or `/meta/wild/<slug>`) into [`ArchetypeData`].
#[must_use]
pub fn parse_archetype_page(
    html: &str,
    slug: &str,
    class_key: &str,
    is_wild: bool,
) -> Option<ArchetypeData> {
    let stream = extract_rsc_stream(html);
    if stream.is_empty() {
        return None;
    }

    let tabs_json = extract_json_object_at_marker(&stream, r#"{"tabs":[{"key":"ALL""#)
        .or_else(|| extract_json_object_at_marker(&stream, r#"{"tabs":[{"key":"#))?;

    let wrapper: TabsWrapper = serde_json::from_str(tabs_json).ok()?;
    if wrapper.tabs.is_empty() {
        return None;
    }

    let mut seen_codes = HashSet::new();
    let mut deck_codes = Vec::new();
    for m in DECK_CODE_RE.find_iter(&stream) {
        let code = m.as_str().to_string();
        if seen_codes.insert(code.clone()) {
            deck_codes.push(code);
        }
    }

    Some(ArchetypeData {
        fetched_unix: now_unix(),
        slug: slug.to_string(),
        display_name: extract_display_name(html, slug),
        class_key: normalize_class_key(class_key),
        is_wild,
        deck_codes,
        tabs: wrapper.tabs,
    })
}

fn extract_json_object_at_marker<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    let start = text.find(marker)?;
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;

    for (rel, &b) in bytes[start..].iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
        } else {
            match b {
                b'"' => in_string = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(&text[start..=start + rel]);
                    }
                }
                _ => {}
            }
        }
    }
    None
}

fn extract_display_name(html: &str, slug: &str) -> String {
    if let Some(caps) = TITLE_RE.captures(html) {
        let raw = decode_html_entities(caps[1].trim());
        if let Some((head, _)) = raw.split_once(':') {
            let trimmed = head.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        if let Some((head, _)) = raw.split_once('–') {
            let trimmed = head.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }

    slug.split('-')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut chars = p.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_html_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Rank candidate HSMonk archetypes against the player's active deck.
///
/// Primary signal: exact multiset card overlap against decoded HSMonk popular
/// deckstrings (ignores hero skin differences). Secondary signal: CardID overlap
/// against the archetype's `ALL` mulligan rows.
#[must_use]
pub fn rank_archetype_matches(
    player_deckstring: &str,
    player_card_ids: &HashMap<String, u32>,
    candidates: &[ArchetypeData],
) -> Vec<ArchetypeMatch> {
    let mut player_dbf: HashMap<i32, u32> = HashMap::new();
    let mut player_dbf_total = 0u32;
    if let Ok(decoded) = decode_deckstring(player_deckstring) {
        for (dbf, count) in decoded.cards {
            *player_dbf.entry(dbf).or_insert(0) += count;
            player_dbf_total += count;
        }
    }

    let player_id_total: u32 = player_card_ids.values().copied().sum();
    let mut ranked = Vec::with_capacity(candidates.len());

    for arch in candidates {
        let mut best_list_score = 0.0f64;
        let mut best_matched = 0u32;
        let mut best_denom = player_dbf_total;

        if player_dbf_total > 0 {
            for code in &arch.deck_codes {
                let Ok(decoded) = decode_deckstring(code) else {
                    continue;
                };
                let mut other: HashMap<i32, u32> = HashMap::new();
                let mut other_total = 0u32;
                for (dbf, count) in decoded.cards {
                    *other.entry(dbf).or_insert(0) += count;
                    other_total += count;
                }
                let mut overlap = 0u32;
                for (dbf, &cnt) in &player_dbf {
                    if let Some(&ocnt) = other.get(dbf) {
                        overlap += cnt.min(ocnt);
                    }
                }
                let denom = player_dbf_total.max(other_total);
                let score = if denom > 0 {
                    f64::from(overlap) / f64::from(denom)
                } else {
                    0.0
                };
                if score > best_list_score {
                    best_list_score = score;
                    best_matched = overlap;
                    best_denom = denom;
                }
            }
        }

        let mut row_score = 0.0f64;
        let mut row_matched = 0u32;
        if player_id_total > 0 {
            if let Some(all_tab) = arch.tab("ALL") {
                let arch_ids: HashSet<&str> = all_tab
                    .rows
                    .iter()
                    .filter(|r| !r.card.id.is_empty())
                    .map(|r| r.card.id.as_str())
                    .collect();
                for (cid, &cnt) in player_card_ids {
                    if arch_ids.contains(cid.as_str()) {
                        row_matched += cnt;
                    }
                }
                row_score = f64::from(row_matched) / f64::from(player_id_total);
            }
        }

        let (final_score, matched_cards, total_cards) = if best_list_score > 0.0 {
            (
                (best_list_score + row_score * 0.001).min(1.0),
                best_matched,
                best_denom,
            )
        } else {
            ((row_score * 0.90).min(1.0), row_matched, player_id_total)
        };

        ranked.push(ArchetypeMatch {
            archetype: arch.clone(),
            score: final_score,
            matched_cards,
            total_cards,
        });
    }

    ranked.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| b.matched_cards.cmp(&a.matched_cards))
    });
    ranked
}

/// Build UI-ready mulligan card display rows for the offered opening-hand cards.
#[must_use]
pub fn build_mulligan_card_displays(
    offered_cards: &[(i32, String, String)], // (entity_id, card_id, name)
    arch: Option<&ArchetypeData>,
    opponent_tab_key: &str,
    use_matchup_mode: bool,
) -> (Vec<MulliganCardDisplay>, bool, Option<f64>) {
    let opp_tab = arch.and_then(|a| {
        if opponent_tab_key.is_empty() {
            None
        } else {
            a.tab(opponent_tab_key)
        }
    });
    let all_tab = arch.and_then(|a| a.tab("ALL"));
    let has_opp_tab = opp_tab.is_some();
    let header_tab = if use_matchup_mode && opp_tab.is_some() {
        opp_tab
    } else {
        all_tab
    };
    let base_wr_pct = header_tab.map(|t| t.base_wr * 100.0);

    let mut out = Vec::with_capacity(offered_cards.len());
    for (entity_id, card_id, fallback_name) in offered_cards {
        let mut used_row: Option<&MulliganCardRow> = None;
        let mut used_tab: Option<&MulliganTab> = None;
        let mut fell_back_to_all = false;

        if let Some(a) = arch {
            if use_matchup_mode {
                if let Some(ot) = opp_tab {
                    if let Some(r) = a.card_row(&ot.key, card_id) {
                        if r.mulligan_wr.is_some() && r.mulligan_n >= MIN_MATCHUP_SAMPLE_SIZE {
                            used_row = Some(r);
                            used_tab = Some(ot);
                        }
                    }
                }
            }
            if used_row.is_none() {
                if let Some(at) = all_tab {
                    if let Some(r) = a.card_row("ALL", card_id) {
                        used_row = Some(r);
                        used_tab = Some(at);
                        fell_back_to_all = use_matchup_mode && has_opp_tab;
                    }
                }
            }
        }

        if let Some(row) = used_row {
            let mulligan_wr_pct = row.mulligan_wr.map(|v| v * 100.0);
            let base = used_tab.map(|t| t.base_wr * 100.0).unwrap_or(50.0);
            let impact_pct = mulligan_wr_pct.map(|wr| wr - base);
            let kept_pct = row.keep.map(|v| v * 100.0);
            let drawn_wr_pct = row.drawn_wr.map(|v| v * 100.0);

            let mut verdict = row
                .verdict
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if verdict.is_empty() {
                if let Some(imp) = impact_pct {
                    verdict = if imp >= 2.0 {
                        "keep".to_string()
                    } else if imp <= -2.0 {
                        "toss".to_string()
                    } else {
                        "depends".to_string()
                    };
                }
            }

            let name = if !row.card.name.is_empty() {
                row.card.name.clone()
            } else {
                fallback_name.clone()
            };

            out.push(MulliganCardDisplay {
                entity_id: *entity_id,
                card_id: card_id.clone(),
                name,
                verdict,
                mulligan_wr_pct,
                impact_pct,
                kept_pct,
                sample_size: row.mulligan_n,
                drawn_wr_pct,
                fell_back_to_all,
            });
        } else {
            out.push(MulliganCardDisplay {
                entity_id: *entity_id,
                card_id: card_id.clone(),
                name: fallback_name.clone(),
                ..Default::default()
            });
        }
    }

    (out, has_opp_tab, base_wr_pct)
}

/// Infer whether a Blizzard deckstring is Wild (`format == 1`).
#[must_use]
pub fn is_wild_deckstring(deckstring: &str) -> bool {
    decode_deckstring(deckstring)
        .map(|d| d.format == DeckFormat::Wild)
        .unwrap_or(false)
}

/// Async HSMonk fetcher + matcher with 6-hour disk cache under
/// `~/.cache/battlegrounds-tracker/hsmonk/`.
pub async fn fetch_for_deck(
    deckstring: String,
    player_card_ids: HashMap<String, u32>,
    class_key: String,
    is_wild: bool,
    force_refresh: bool,
) -> Result<Vec<ArchetypeMatch>, String> {
    let class_key = normalize_class_key(&class_key);
    if class_key.is_empty() {
        return Err("Unknown player class".to_string());
    }

    let cache_dir = cache_dir();
    if let Some(ref dir) = cache_dir {
        let _ = std::fs::create_dir_all(dir);
    }

    let client = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(12))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let now = now_unix();
    let index = load_or_fetch_meta_index(&client, cache_dir.as_ref(), is_wild, now, force_refresh)
        .await
        .ok_or_else(|| "HSMonk unreachable".to_string())?;

    let class_entries: Vec<ArchetypeIndexEntry> = index
        .entries
        .into_iter()
        .filter(|e| e.class_key.eq_ignore_ascii_case(&class_key))
        .collect();

    if class_entries.is_empty() {
        return Err(format!("No HSMonk decks for {class_key}"));
    }

    let mut loaded: Vec<ArchetypeData> = Vec::with_capacity(class_entries.len());
    let mut to_fetch: Vec<ArchetypeIndexEntry> = Vec::new();

    for entry in class_entries {
        if !force_refresh {
            if let Some(cached) = load_archetype_cache(cache_dir.as_ref(), &entry, now, CACHE_TTL_SECS)
            {
                loaded.push(cached);
                continue;
            }
        }
        to_fetch.push(entry);
    }

    // Fetch missing/stale class archetypes in small batches of 3
    for chunk in to_fetch.chunks(3) {
        let mut handles = Vec::with_capacity(chunk.len());
        for entry in chunk {
            let client = client.clone();
            let entry = entry.clone();
            let cache_dir = cache_dir.clone();
            handles.push(tokio::spawn(async move {
                fetch_single_archetype(&client, cache_dir.as_ref(), &entry, now).await
            }));
        }
        for h in handles {
            if let Ok(Some(data)) = h.await {
                loaded.push(data);
            }
        }
    }

    if loaded.is_empty() {
        return Err("Failed to load HSMonk archetype stats".to_string());
    }

    Ok(rank_archetype_matches(&deckstring, &player_card_ids, &loaded))
}

async fn load_or_fetch_meta_index(
    client: &reqwest::Client,
    cache_dir: Option<&PathBuf>,
    is_wild: bool,
    now: u64,
    force_refresh: bool,
) -> Option<MetaIndexCache> {
    if !force_refresh {
        if let Some(cached) = load_meta_index_cache(cache_dir, is_wild, now, CACHE_TTL_SECS) {
            return Some(cached);
        }
    }

    let url = if is_wild { WILD_META_URL } else { STANDARD_META_URL };
    if let Ok(resp) = client.get(url).send().await {
        if resp.status().is_success() {
            if let Ok(html) = resp.text().await {
                let entries = parse_meta_index(&html, is_wild);
                if !entries.is_empty() {
                    let cache = MetaIndexCache {
                        fetched_unix: now,
                        is_wild,
                        entries,
                    };
                    save_meta_index_cache(cache_dir, &cache);
                    return Some(cache);
                }
            }
        }
    }

    // Stale fallback when offline
    load_meta_index_cache(cache_dir, is_wild, now, u64::MAX)
}

async fn fetch_single_archetype(
    client: &reqwest::Client,
    cache_dir: Option<&PathBuf>,
    entry: &ArchetypeIndexEntry,
    now: u64,
) -> Option<ArchetypeData> {
    let url = entry.url();
    if let Ok(resp) = client.get(&url).send().await {
        if resp.status().is_success() {
            if let Ok(html) = resp.text().await {
                if let Some(parsed) =
                    parse_archetype_page(&html, &entry.slug, &entry.class_key, entry.is_wild)
                {
                    save_archetype_cache(cache_dir, &parsed);
                    return Some(parsed);
                }
            }
        }
    }

    // Stale fallback
    load_archetype_cache(cache_dir, entry, now, u64::MAX)
}

fn cache_dir() -> Option<PathBuf> {
    if let Some(proj) = directories::BaseDirs::new() {
        return Some(
            proj.cache_dir()
                .join("battlegrounds-tracker")
                .join("hsmonk"),
        );
    }
    std::env::var_os("HOME").map(|h| {
        PathBuf::from(h)
            .join(".cache")
            .join("battlegrounds-tracker")
            .join("hsmonk")
    })
}

fn meta_index_path(dir: &PathBuf, is_wild: bool) -> PathBuf {
    dir.join(if is_wild {
        "meta_wild.json"
    } else {
        "meta_standard.json"
    })
}

fn archetype_path(dir: &PathBuf, is_wild: bool, slug: &str) -> PathBuf {
    let safe: String = slug
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    dir.join(format!(
        "{}_{safe}.json",
        if is_wild { "wild" } else { "std" }
    ))
}

fn load_meta_index_cache(
    cache_dir: Option<&PathBuf>,
    is_wild: bool,
    now: u64,
    ttl_secs: u64,
) -> Option<MetaIndexCache> {
    let path = meta_index_path(cache_dir?, is_wild);
    let raw = std::fs::read_to_string(path).ok()?;
    let cache: MetaIndexCache = serde_json::from_str(&raw).ok()?;
    if !cache.entries.is_empty() && now.saturating_sub(cache.fetched_unix) <= ttl_secs {
        Some(cache)
    } else {
        None
    }
}

fn save_meta_index_cache(cache_dir: Option<&PathBuf>, cache: &MetaIndexCache) {
    let Some(dir) = cache_dir else { return };
    if let Ok(json) = serde_json::to_string(cache) {
        let _ = std::fs::write(meta_index_path(dir, cache.is_wild), json);
    }
}

fn load_archetype_cache(
    cache_dir: Option<&PathBuf>,
    entry: &ArchetypeIndexEntry,
    now: u64,
    ttl_secs: u64,
) -> Option<ArchetypeData> {
    let path = archetype_path(cache_dir?, entry.is_wild, &entry.slug);
    let raw = std::fs::read_to_string(path).ok()?;
    let data: ArchetypeData = serde_json::from_str(&raw).ok()?;
    if !data.tabs.is_empty() && now.saturating_sub(data.fetched_unix) <= ttl_secs {
        Some(data)
    } else {
        None
    }
}

fn save_archetype_cache(cache_dir: Option<&PathBuf>, data: &ArchetypeData) {
    let Some(dir) = cache_dir else { return };
    if let Ok(json) = serde_json::to_string(data) {
        let _ = std::fs::write(archetype_path(dir, data.is_wild, &data.slug), json);
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rsc_meta_index_and_archetype_page() {
        let meta_html = r#"<html><script>self.__next_f.push([1,"[\"$\",\"li\",\"rogue:ayaya-rogue\",{}] [\"$\",\"li\",\"druid:chef-druid\",{}]"])</script></html>"#;
        let idx = parse_meta_index(meta_html, false);
        assert_eq!(idx.len(), 2);
        assert_eq!(idx[0].class_key, "rogue");
        assert_eq!(idx[0].slug, "ayaya-rogue");
        assert_eq!(idx[0].url(), "https://hsmonk.com/meta/ayaya-rogue");

        let arch_html = r#"<html><head><title>Ayaya Rogue: mulligan guide – HSMonk</title></head>
        <script>self.__next_f.push([1,"prefix {\"tabs\":[{\"key\":\"ALL\",\"label\":\"All\",\"cls\":null,\"base\":0.51,\"rows\":[{\"card\":{\"id\":\"JAIL_504\",\"name\":\"Aya, Lotus Kingpin\",\"cost\":6},\"verdict\":\"keep\",\"keep\":0.97,\"mulliganWr\":0.63,\"mulliganN\":18331,\"drawnWr\":0.56,\"drawnN\":48436}]},{\"key\":\"SHAMAN\",\"label\":\"Shaman\",\"cls\":\"SHAMAN\",\"base\":0.45,\"rows\":[{\"card\":{\"id\":\"JAIL_504\",\"name\":\"Aya, Lotus Kingpin\",\"cost\":6},\"verdict\":\"keep\",\"keep\":0.98,\"mulliganWr\":0.57,\"mulliganN\":50,\"drawnWr\":0.52,\"drawnN\":1200}]}]} AAECAaIHCMODB4aoB4eoB4ioB+WvB6XYB4jZB8OLCAuRnwT3nwTZogaQgwfBlwe0wQfFwQfVxQek2AeR2QeN2gcAAA=="])</script></html>"#;

        let arch = parse_archetype_page(arch_html, "ayaya-rogue", "rogue", false).unwrap();
        assert_eq!(arch.display_name, "Ayaya Rogue");
        assert_eq!(arch.tabs.len(), 2);
        assert_eq!(arch.deck_codes.len(), 1);

        // User's AYAYA deck with a different hero skin matches 30/30 cards!
        let user_code = "AAECAYO6AgjDgweGqAeHqAeIqAflrwel2AeI2QfDiwgLkZ8E958E2aIGkIMHwZcHtMEHxcEH1cUHpNgHkdkHjdoHAAA=";
        let ranked = rank_archetype_matches(user_code, &HashMap::new(), &[arch.clone()]);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].matched_cards, 30);
        assert!(ranked[0].score > 0.99);

        // Matchup sample < 100 falls back to ALL with fell_back_to_all = true
        let offered = vec![(55, "JAIL_504".to_string(), "Aya".to_string())];
        let (rows, has_opp, base_wr) = build_mulligan_card_displays(&offered, Some(&arch), "SHAMAN", true);
        assert!(has_opp);
        assert!((base_wr.unwrap() - 45.0).abs() < 0.01);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].fell_back_to_all);
        assert!((rows[0].mulligan_wr_pct.unwrap() - 63.0).abs() < 0.01);
        assert!((rows[0].impact_pct.unwrap() - 12.0).abs() < 0.01);
        assert!((rows[0].kept_pct.unwrap() - 97.0).abs() < 0.01);
    }
}
