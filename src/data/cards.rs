//! Card database for mapping between CardID and DBF ID.
//!
//! The HSReplay/Tier7 API uses DBF IDs (numeric) while the game logs use CardIDs (string).
//! This module provides lookups between these formats and hero name mapping.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use tracing::{debug, info};

/// URL for HearthstoneJSON cards data.
const CARDS_JSON_URL: &str = "https://api.hearthstonejson.com/v1/latest/enUS/cards.json";

/// Information about a single card.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CardInfo {
    /// String card ID (e.g., "TB_BaconShop_HERO_01")
    #[serde(rename = "id")]
    pub card_id: String,

    /// Numeric DBF ID used by API
    #[serde(rename = "dbfId")]
    pub dbf_id: i32,

    /// Card name
    pub name: String,

    /// Card type (HERO, MINION, SPELL, etc.)
    #[serde(rename = "type", default)]
    pub card_type: String,

    /// Card set (BATTLEGROUNDS, etc.)
    #[serde(default)]
    pub set: String,

    /// Whether this is a Battlegrounds-specific card
    #[serde(default)]
    pub battlegrounds: bool,

    /// For hero skins, the DBF ID of the base hero.
    /// Used to map skin variants to their base hero for guide lookups.
    #[serde(rename = "battlegroundsSkinParentId", default)]
    pub skin_parent_id: Option<i32>,

    /// Battlegrounds tavern tier (1-7).
    #[serde(rename = "techLevel", default)]
    pub tech_level: Option<i32>,

    /// Tribes ("MURLOC", "MECH", "ALL", ...).
    #[serde(default)]
    pub races: Vec<String>,

    /// Keywords/mechanics ("BATTLECRY", "DEATHRATTLE", "BACON_TIMEWARPED", ...).
    #[serde(default)]
    pub mechanics: Vec<String>,

    /// Minion in the Battlegrounds tavern pool.
    #[serde(rename = "isBattlegroundsPoolMinion", default)]
    pub is_bg_pool_minion: bool,

    /// Tavern spell in the Battlegrounds pool.
    #[serde(rename = "isBattlegroundsPoolSpell", default)]
    pub is_bg_pool_spell: bool,

    /// Only offered in Duos.
    #[serde(rename = "isBattlegroundsDuosExclusive", default)]
    pub bg_duos_exclusive: bool,

    /// For a normal card: the golden version's DBF id.
    #[serde(rename = "battlegroundsPremiumDbfId", default)]
    pub bg_premium_dbf_id: Option<i32>,

    /// For a golden card: the normal version's DBF id.
    #[serde(rename = "battlegroundsNormalDbfId", default)]
    pub bg_normal_dbf_id: Option<i32>,

    /// Keywords mentioned in the text ("DIVINE_SHIELD", "BACON_BLOOD_GEM_TOOLTIP", ...).
    #[serde(rename = "referencedTags", default)]
    pub referenced_tags: Vec<String>,

    #[serde(default)]
    pub attack: Option<i32>,

    #[serde(default)]
    pub health: Option<i32>,

    /// Mana cost (Constructed cards).
    #[serde(default)]
    pub cost: Option<i32>,

    /// Card rarity ("COMMON", "RARE", "EPIC", "LEGENDARY", "FREE").
    #[serde(default)]
    pub rarity: String,

    /// Primary class ("MAGE", "PRIEST", "WARLOCK", "NEUTRAL", ...).
    #[serde(rename = "cardClass", default)]
    pub card_class: String,

    /// Multi-class list for dual/tri-class cards.
    #[serde(default)]
    pub classes: Vec<String>,

    /// Whether the card is collectible in Constructed.
    #[serde(default)]
    pub collectible: bool,

    /// Spell school ("FIRE", "FROST", "ARCANE", "NATURE", "SHADOW", "HOLY", "FEL").
    #[serde(rename = "spellSchool", default)]
    pub spell_school: Option<String>,

    /// Card text (with <b> markup).
    #[serde(default)]
    pub text: Option<String>,

    /// Card text in the interface language, for display only: `text` stays
    /// English because keyword and deck logic reads it.
    #[serde(skip)]
    pub local_text: Option<String>,
}

impl CardInfo {
    /// Card text to show.
    #[must_use]
    pub fn display_text(&self) -> &str {
        self.local_text.as_deref().or(self.text.as_deref()).unwrap_or("")
    }

    /// Check if this is a Battlegrounds hero.
    pub fn is_bg_hero(&self) -> bool {
        self.card_type == "HERO"
            && (self.card_id.starts_with("TB_BaconShop_HERO_")
                || self.card_id.starts_with("BG_")
                || self.set == "BATTLEGROUNDS"
                || self.battlegrounds)
    }

    /// Check if this card is a Constructed Secret.
    #[must_use]
    pub fn is_secret(&self) -> bool {
        self.mechanics.iter().any(|m| m == "SECRET")
    }

    /// Check if this card has Deathrattle.
    #[must_use]
    pub fn has_deathrattle(&self) -> bool {
        self.mechanics.iter().any(|m| m == "DEATHRATTLE")
    }

    /// Check if this card is a Dragon (or All-tribe Amalgam).
    #[must_use]
    pub fn is_dragon(&self) -> bool {
        self.races.iter().any(|r| r == "DRAGON" || r == "ALL")
    }

    /// Check if this card belongs to `class_name` (supports multi-class cards).
    #[must_use]
    pub fn belongs_to_class(&self, class_name: &str) -> bool {
        if self.card_class.eq_ignore_ascii_case(class_name) {
            return true;
        }
        self.classes
            .iter()
            .any(|c| c.eq_ignore_ascii_case(class_name))
    }

    /// Infer from card text whether this card places cards on the bottom of a deck.
    #[must_use]
    pub fn puts_at_bottom(&self) -> bool {
        self.text.as_deref().is_some_and(|t| {
            let lower = t.to_lowercase();
            lower.contains("bottom of your deck")
                || lower.contains("bottom of their deck")
                || lower.contains("bottom of the deck")
        })
    }

    /// Infer from card text whether this card places cards on top of a deck.
    #[must_use]
    pub fn puts_at_top(&self) -> bool {
        self.text.as_deref().is_some_and(|t| {
            let lower = t.to_lowercase();
            lower.contains("top of your deck")
                || lower.contains("top of their deck")
                || lower.contains("top of the deck")
        })
    }
}

/// Alert emitted when a Hearthstone patch changes the rules text of a card
/// whose behavior is hard-coded in our Constructed edge-case engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardTextDrift {
    pub card_id: String,
    pub role: String,
    pub before: String,
    pub after: String,
}

/// Compact global card metadata cached when `CardDatabase` loads `cards.json`,
/// used by UI panels and the Arena synergy engine without needing a DB handle.
#[derive(Debug, Clone, Default)]
pub struct CardMeta {
    pub card_id: String,
    pub name: String,
    pub card_class: Option<String>,
    pub card_type: String,
    pub cost: Option<i32>,
    pub races: Vec<String>,
    pub mechanics: Vec<String>,
    pub referenced_tags: Vec<String>,
    pub spell_school: Option<String>,
    pub text: String,
}

fn global_card_meta() -> &'static std::sync::RwLock<HashMap<String, CardMeta>> {
    static META: std::sync::OnceLock<std::sync::RwLock<HashMap<String, CardMeta>>> =
        std::sync::OnceLock::new();
    META.get_or_init(|| std::sync::RwLock::new(HashMap::new()))
}

/// Look up full compact card metadata by `card_id`.
#[must_use]
pub fn card_meta_for_id(card_id: &str) -> Option<CardMeta> {
    global_card_meta().read().ok()?.get(card_id).cloned()
}

/// Look up a card's Hearthstone class (e.g. `"MAGE"`, `"DEATHKNIGHT"`) by `card_id`.
#[must_use]
pub fn card_class_for_id(card_id: &str) -> Option<String> {
    global_card_meta()
        .read()
        .ok()?
        .get(card_id)
        .and_then(|m| m.card_class.clone())
}

/// Look up a card's display name by `card_id` (localized when available).
#[must_use]
pub fn card_name_for_id(card_id: &str) -> Option<String> {
    let en = global_card_meta()
        .read()
        .ok()?
        .get(card_id)
        .map(|m| m.name.clone())?;
    Some(local_name(card_id, &en))
}

/// Look up all `card_id`s sharing the same English card name as `card_id`
/// (resolves Core/Legacy/reprint IDs like `CORE_REV_023` <-> `REV_023`).
#[must_use]
pub fn sibling_card_ids_by_name(card_id: &str) -> Vec<String> {
    let Ok(meta) = global_card_meta().read() else {
        return Vec::new();
    };
    let Some(target) = meta.get(card_id) else {
        return Vec::new();
    };
    meta.iter()
        .filter(|(id, m)| id.as_str() != card_id && m.name == target.name)
        .map(|(id, _)| id.clone())
        .collect()
}

/// A card's name in the interface language when the database isn't at hand
/// (preview samples); `english` until the translations are downloaded.
#[must_use]
pub fn local_name(card_id: &str, english: &str) -> String {
    static NAMES: std::sync::Mutex<Option<HashMap<String, String>>> = std::sync::Mutex::new(None);
    if crate::i18n::lang() == crate::i18n::Lang::En {
        return english.to_string();
    }
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if names.is_none() {
        let path = CardDatabase::new().local_cache_path(crate::i18n::lang().card_locale());
        *names = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<LocalCard>>(&s).ok())
            .map(|cards| cards.into_iter().map(|c| (c.id, c.name)).collect());
    }
    names
        .as_ref()
        .and_then(|n| {
            n.get(card_id)
                .or_else(|| n.get(card_id.strip_prefix("CORE_")?))
        })
        .filter(|n| !n.is_empty())
        .map_or_else(|| english.to_string(), Clone::clone)
}

/// Name and text of a card in another language.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct LocalCard {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    text: Option<String>,
}

/// Lightweight cache metadata for 12-hour ETag freshness checks.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CardsMeta {
    pub etag: Option<String>,
    pub checked_at_epoch: u64,
    #[serde(default)]
    pub drift_alerts: Vec<CardTextDrift>,
}

/// Card database for lookups.
pub struct CardDatabase {
    /// Map from CardID to CardInfo
    by_card_id: HashMap<String, CardInfo>,
    /// Map from DBF ID to CardInfo
    by_dbf_id: HashMap<i32, CardInfo>,
    /// Data directory for caching
    data_dir: PathBuf,
}

impl CardDatabase {
    /// Create a new card database with XDG data directory.
    pub fn new() -> Self {
        let data_dir = directories::ProjectDirs::from("net", "hsreplay", "battlegrounds-tracker")
            .map(|dirs| dirs.data_dir().to_path_buf())
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(|home| PathBuf::from(home).join(".local/share/battlegrounds-tracker"))
                    .unwrap_or_else(|| PathBuf::from("."))
            });

        Self {
            by_card_id: HashMap::new(),
            by_dbf_id: HashMap::new(),
            data_dir,
        }
    }

    /// Create a card database with custom data directory (for testing).
    pub fn with_data_dir(data_dir: PathBuf) -> Self {
        Self {
            by_card_id: HashMap::new(),
            by_dbf_id: HashMap::new(),
            data_dir,
        }
    }

    /// Load card database from cache or download if needed.
    pub async fn load(&mut self) -> Result<(), CardDatabaseError> {
        // Try loading from cache first
        if self.load_from_cache()? {
            return Ok(());
        }

        // Download and cache
        self.download_and_cache().await
    }

    /// Load card database synchronously from cache only.
    pub fn load_cached(&mut self) -> Result<bool, CardDatabaseError> {
        let loaded = self.load_from_cache()?;
        let locale = crate::i18n::lang().card_locale();
        if loaded && locale != "enUS" {
            self.localize_from_cache(locale);
        }
        Ok(loaded)
    }

    fn local_cache_path(&self, locale: &str) -> PathBuf {
        self.data_dir.join(format!("cards_{locale}.json"))
    }

    fn localize_from_cache(&mut self, locale: &str) -> bool {
        let Some(cards) = std::fs::read_to_string(self.local_cache_path(locale))
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<LocalCard>>(&s).ok())
        else {
            return false;
        };
        self.apply_local(cards);
        true
    }

    /// Shows card names and texts in the interface language. Call it after the
    /// English database is loaded; `patched` forces a new download. Offline,
    /// the last download is used, else the cards stay in English.
    pub async fn localize(&mut self, patched: bool) {
        let locale = crate::i18n::lang().card_locale();
        if locale == "enUS" || !self.is_loaded() {
            return;
        }
        let path = self.local_cache_path(locale);
        let fresh = path
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age.as_secs() < 7 * 24 * 60 * 60));
        if fresh && !patched && self.localize_from_cache(locale) {
            return;
        }
        match Self::download_local(locale).await {
            Ok(cards) => {
                // Only names and texts are kept, a fraction of the full file.
                if let Ok(json) = serde_json::to_string(&cards)
                    && let Err(e) = std::fs::write(&path, json)
                {
                    debug!("Could not cache {locale} cards: {e}");
                }
                info!("Downloaded {} card names in {locale}", cards.len());
                self.apply_local(cards);
            }
            Err(e) => {
                tracing::warn!("Card names in {locale} unavailable: {e}");
                self.localize_from_cache(locale);
            }
        }
    }

    async fn download_local(locale: &str) -> Result<Vec<LocalCard>, CardDatabaseError> {
        let net = |e: reqwest::Error| CardDatabaseError::NetworkError(e.to_string());
        let content = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(net)?
            .get(CARDS_JSON_URL.replace("enUS", locale))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(net)?
            .text()
            .await
            .map_err(net)?;
        serde_json::from_str(&content).map_err(|e| CardDatabaseError::ParseError(e.to_string()))
    }

    fn apply_local(&mut self, cards: Vec<LocalCard>) {
        for local in cards {
            let Some(card) = self.by_card_id.get_mut(&local.id) else { continue };
            if !local.name.is_empty() {
                card.name = local.name;
            }
            card.local_text = local.text;
            self.by_dbf_id.insert(card.dbf_id, card.clone());
        }
    }

    /// Load cards directly from a JSON string (useful for deterministic tests).
    pub fn load_from_json_str(&mut self, content: &str) -> Result<(), CardDatabaseError> {
        self.parse_cards_json(content)
    }

    /// Insert a single card directly (useful for unit tests).
    pub fn insert_card(&mut self, card: CardInfo) {
        self.by_dbf_id.insert(card.dbf_id, card.clone());
        self.by_card_id.insert(card.card_id.clone(), card);
    }

    /// Check if any card in `registry` (`(card_id, role)`) changed rules text
    /// compared to `previous_texts`.
    #[must_use]
    pub fn detect_text_drift(
        &self,
        previous_texts: &HashMap<String, String>,
        registry: &[(&str, &str)],
    ) -> Vec<CardTextDrift> {
        let mut alerts = Vec::new();
        for &(cid, role) in registry {
            let before = previous_texts.get(cid).map(String::as_str).unwrap_or("");
            let after = self
                .by_card_id
                .get(cid)
                .and_then(|c| c.text.as_deref())
                .unwrap_or("");
            if !before.is_empty() && !after.is_empty() && before != after {
                alerts.push(CardTextDrift {
                    card_id: cid.to_string(),
                    role: role.to_string(),
                    before: before.to_string(),
                    after: after.to_string(),
                });
            }
        }
        alerts
    }

    /// Snapshot current card rules text for the given card IDs (used before refreshing).
    #[must_use]
    pub fn snapshot_texts(&self, card_ids: &[&str]) -> HashMap<String, String> {
        let mut out = HashMap::new();
        for &cid in card_ids {
            if let Some(text) = self.by_card_id.get(cid).and_then(|c| c.text.as_ref()) {
                out.insert(cid.to_string(), text.clone());
            }
        }
        out
    }

    /// Result of an automatic HearthstoneJSON patch check.
    /// Check HearthstoneJSON ETag on every startup (fast 4s HEAD request) and
    /// re-download immediately whenever a new patch lands, clearing stale card
    /// renders so reworked minions/spells reflect updated stats & text right away.
    pub async fn refresh_if_stale(
        &mut self,
        registry: &[(&str, &str)],
    ) -> Result<(bool, Vec<CardTextDrift>), CardDatabaseError> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let meta_path = self.data_dir.join("cards_meta.json");
        let mut meta: CardsMeta = std::fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        // If cards.json was just downloaded seconds ago (e.g. first launch), skip the redundant HEAD check.
        if self.is_loaded() && now.saturating_sub(meta.checked_at_epoch) < 60 {
            return Ok((false, meta.drift_alerts));
        }

        // Fast HEAD check so offline startups never stall.
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(4))
            .build()
            .map_err(|e| CardDatabaseError::NetworkError(e.to_string()))?;

        let head_resp = match client.head(CARDS_JSON_URL).send().await {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                debug!("HearthstoneJSON HEAD returned HTTP {}; keeping cached cards", r.status());
                return Ok((false, meta.drift_alerts));
            }
            Err(e) => {
                debug!("HearthstoneJSON HEAD skipped (offline/timeout): {e}");
                return Ok((false, meta.drift_alerts));
            }
        };

        let remote_etag = head_resp
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(String::from);

        if self.is_loaded()
            && remote_etag.is_some()
            && remote_etag == meta.etag
        {
            meta.checked_at_epoch = now;
            if let Ok(json) = serde_json::to_string_pretty(&meta) {
                let _ = std::fs::write(&meta_path, json);
            }
            return Ok((false, meta.drift_alerts));
        }

        info!(
            "New HearthstoneJSON patch detected (ETag {:?} -> {:?}); updating card database...",
            meta.etag, remote_etag
        );
        let ids: Vec<&str> = registry.iter().map(|&(id, _)| id).collect();
        let before_texts = self.snapshot_texts(&ids);
        self.download_and_cache().await?;
        crate::services::card_art::CardArtService::clear_render_caches();

        let alerts = self.detect_text_drift(&before_texts, registry);
        for alert in &alerts {
            tracing::warn!(
                "Card text drift detected for {} ({}): '{}' -> '{}'",
                alert.card_id,
                alert.role,
                alert.before,
                alert.after
            );
        }
        meta.etag = remote_etag;
        meta.checked_at_epoch = now;
        if !alerts.is_empty() {
            meta.drift_alerts = alerts.clone();
        }
        if let Ok(json) = serde_json::to_string_pretty(&meta) {
            let _ = std::fs::write(&meta_path, json);
        }
        Ok((true, alerts))
    }

    /// Check if the database is loaded.
    pub fn is_loaded(&self) -> bool {
        !self.by_card_id.is_empty()
    }

    /// Get card info by CardID.
    /// All cards.
    pub fn iter(&self) -> impl Iterator<Item = &CardInfo> {
        self.by_card_id.values()
    }

    pub fn get_by_card_id(&self, card_id: &str) -> Option<&CardInfo> {
        self.by_card_id.get(card_id)
    }

    /// Get card info by DBF ID.
    pub fn get_by_dbf_id(&self, dbf_id: i32) -> Option<&CardInfo> {
        self.by_dbf_id.get(&dbf_id)
    }

    /// Get DBF ID from CardID.
    pub fn card_id_to_dbf_id(&self, card_id: &str) -> Option<i32> {
        self.by_card_id.get(card_id).map(|c| c.dbf_id)
    }

    /// Get CardID from DBF ID.
    pub fn dbf_id_to_card_id(&self, dbf_id: i32) -> Option<&str> {
        self.by_dbf_id.get(&dbf_id).map(|c| c.card_id.as_str())
    }

    /// Get hero name from CardID.
    pub fn hero_name(&self, card_id: &str) -> Option<&str> {
        self.by_card_id
            .get(card_id)
            .filter(|c| c.card_type == "HERO")
            .map(|c| c.name.as_str())
    }

    /// Get hero name from DBF ID.
    pub fn hero_name_by_dbf(&self, dbf_id: i32) -> Option<&str> {
        self.by_dbf_id
            .get(&dbf_id)
            .filter(|c| c.card_type == "HERO")
            .map(|c| c.name.as_str())
    }

    /// Get the base hero DBF ID for a card.
    ///
    /// If the card is a skin, returns the parent hero's DBF ID.
    /// Otherwise, returns the card's own DBF ID.
    /// This is useful for API lookups that require base hero IDs.
    pub fn get_base_hero_dbf_id(&self, card_id: &str) -> Option<i32> {
        self.by_card_id.get(card_id).map(|card| {
            // If this is a skin, return the parent's DBF ID
            card.skin_parent_id.unwrap_or(card.dbf_id)
        })
    }

    /// Get the base hero DBF ID from a DBF ID.
    ///
    /// If the DBF ID corresponds to a skin, returns the parent hero's DBF ID.
    /// Otherwise, returns the input DBF ID.
    pub fn resolve_skin_to_base(&self, dbf_id: i32) -> i32 {
        self.by_dbf_id
            .get(&dbf_id)
            .and_then(|card| card.skin_parent_id)
            .unwrap_or(dbf_id)
    }

    /// Get all Battlegrounds heroes.
    pub fn bg_heroes(&self) -> impl Iterator<Item = &CardInfo> {
        self.by_card_id.values().filter(|c| c.is_bg_hero())
    }

    /// Get the number of loaded cards.
    pub fn len(&self) -> usize {
        self.by_card_id.len()
    }

    /// Check if the database is empty.
    pub fn is_empty(&self) -> bool {
        self.by_card_id.is_empty()
    }

    /// Load from cached file.
    fn load_from_cache(&mut self) -> Result<bool, CardDatabaseError> {
        let cache_path = self.data_dir.join("cards.json");

        if !cache_path.exists() {
            debug!("No cached cards.json found at {:?}", cache_path);
            return Ok(false);
        }

        // Check if cache is fresh (less than 7 days old)
        if let Ok(metadata) = cache_path.metadata()
            && let Ok(modified) = metadata.modified()
        {
            let age = std::time::SystemTime::now()
                .duration_since(modified)
                .unwrap_or_default();
            if age > std::time::Duration::from_secs(7 * 24 * 60 * 60) {
                info!(
                    "Cached cards.json is stale ({} days old)",
                    age.as_secs() / 86400
                );
                return Ok(false);
            }
        }

        let content = std::fs::read_to_string(&cache_path)
            .map_err(|e| CardDatabaseError::IoError(e.to_string()))?;

        self.parse_cards_json(&content)?;
        info!(
            "Loaded {} cards from cache ({} BG heroes)",
            self.by_card_id.len(),
            self.bg_heroes().count()
        );

        Ok(true)
    }

    /// Download cards.json and cache it.
    async fn download_and_cache(&mut self) -> Result<(), CardDatabaseError> {
        info!("Downloading cards.json from HearthstoneJSON...");

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| CardDatabaseError::NetworkError(e.to_string()))?;

        let response = client
            .get(CARDS_JSON_URL)
            .send()
            .await
            .map_err(|e| CardDatabaseError::NetworkError(e.to_string()))?;

        if !response.status().is_success() {
            return Err(CardDatabaseError::NetworkError(format!(
                "HTTP {}: {}",
                response.status(),
                response.status().canonical_reason().unwrap_or("Unknown")
            )));
        }

        let etag = response
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(String::from);

        let content = response
            .text()
            .await
            .map_err(|e| CardDatabaseError::NetworkError(e.to_string()))?;

        // Parse first to validate
        self.parse_cards_json(&content)?;

        // Cache to disk
        std::fs::create_dir_all(&self.data_dir)
            .map_err(|e| CardDatabaseError::IoError(e.to_string()))?;

        let cache_path = self.data_dir.join("cards.json");
        std::fs::write(&cache_path, &content)
            .map_err(|e| CardDatabaseError::IoError(e.to_string()))?;

        // Save freshness metadata so refresh_if_stale() won't immediately re-download
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let meta = CardsMeta {
            etag,
            checked_at_epoch: now,
            drift_alerts: Vec::new(),
        };
        if let Ok(meta_json) = serde_json::to_string_pretty(&meta) {
            let _ = std::fs::write(self.data_dir.join("cards_meta.json"), meta_json);
        }

        info!(
            "Downloaded and cached {} cards ({} BG heroes)",
            self.by_card_id.len(),
            self.bg_heroes().count()
        );

        Ok(())
    }

    /// Parse cards JSON and populate indexes.
    fn parse_cards_json(&mut self, content: &str) -> Result<(), CardDatabaseError> {
        let cards: Vec<CardInfo> = serde_json::from_str(content)
            .map_err(|e| CardDatabaseError::ParseError(e.to_string()))?;

        self.by_card_id.clear();
        self.by_dbf_id.clear();

        for card in cards {
            self.by_dbf_id.insert(card.dbf_id, card.clone());
            self.by_card_id.insert(card.card_id.clone(), card);
        }

        if self.by_card_id.is_empty() {
            return Err(CardDatabaseError::ParseError(
                "No cards found in JSON".to_string(),
            ));
        }

        if let Ok(mut meta) = global_card_meta().write() {
            meta.clear();
            meta.reserve(self.by_card_id.len());
            for (id, c) in &self.by_card_id {
                let cls = (!c.card_class.is_empty()).then(|| c.card_class.clone());
                meta.insert(
                    id.clone(),
                    CardMeta {
                        card_id: id.clone(),
                        name: c.name.clone(),
                        card_class: cls,
                        card_type: c.card_type.clone(),
                        cost: c.cost,
                        races: c.races.clone(),
                        mechanics: c.mechanics.clone(),
                        referenced_tags: c.referenced_tags.clone(),
                        spell_school: c.spell_school.clone(),
                        text: c.text.clone().unwrap_or_default(),
                    },
                );
            }
        }

        Ok(())
    }

    /// Get the data directory path.
    pub fn data_dir(&self) -> &PathBuf {
        &self.data_dir
    }
}

impl Default for CardDatabase {
    fn default() -> Self {
        Self::new()
    }
}

/// Errors that can occur with the card database.
#[derive(Debug)]
pub enum CardDatabaseError {
    /// Network error during download
    NetworkError(String),
    /// I/O error reading/writing cache
    IoError(String),
    /// JSON parsing error
    ParseError(String),
}

impl std::fmt::Display for CardDatabaseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CardDatabaseError::NetworkError(msg) => write!(f, "Network error: {}", msg),
            CardDatabaseError::IoError(msg) => write!(f, "I/O error: {}", msg),
            CardDatabaseError::ParseError(msg) => write!(f, "Parse error: {}", msg),
        }
    }
}

impl std::error::Error for CardDatabaseError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_card_info_is_bg_hero() {
        let bg_hero = CardInfo {
            card_id: "TB_BaconShop_HERO_01".to_string(),
            dbf_id: 56550,
            name: "Millhouse Manastorm".to_string(),
            card_type: "HERO".to_string(),
            set: "BATTLEGROUNDS".to_string(),
            battlegrounds: true,
            skin_parent_id: None,
            ..Default::default()
        };
        assert!(bg_hero.is_bg_hero());

        let bg_hero2 = CardInfo {
            card_id: "BG_HERO_001".to_string(),
            dbf_id: 12345,
            name: "Some Hero".to_string(),
            card_type: "HERO".to_string(),
            set: "".to_string(),
            battlegrounds: false,
            skin_parent_id: None,
            ..Default::default()
        };
        assert!(bg_hero2.is_bg_hero());

        let regular_hero = CardInfo {
            card_id: "HERO_01".to_string(),
            dbf_id: 274,
            name: "Garrosh Hellscream".to_string(),
            card_type: "HERO".to_string(),
            set: "CORE".to_string(),
            battlegrounds: false,
            skin_parent_id: None,
            ..Default::default()
        };
        assert!(!regular_hero.is_bg_hero());

        let minion = CardInfo {
            card_id: "TB_BaconShop_HERO_01".to_string(),
            dbf_id: 12345,
            name: "Not a hero".to_string(),
            card_type: "MINION".to_string(),
            set: "BATTLEGROUNDS".to_string(),
            battlegrounds: true,
            skin_parent_id: None,
            ..Default::default()
        };
        assert!(!minion.is_bg_hero());
    }

    #[test]
    fn test_card_database_creation() {
        let db = CardDatabase::new();
        assert!(!db.is_loaded());
        assert!(db.is_empty());
        assert_eq!(db.len(), 0);
    }

    #[test]
    fn test_card_database_with_custom_dir() {
        let db = CardDatabase::with_data_dir(PathBuf::from("/tmp/test"));
        assert_eq!(db.data_dir(), &PathBuf::from("/tmp/test"));
    }

    #[test]
    fn test_card_database_parse() {
        let mut db = CardDatabase::with_data_dir(PathBuf::from("/tmp/test"));

        let json = r#"[
            {"id": "TB_BaconShop_HERO_01", "dbfId": 56550, "name": "Millhouse Manastorm", "type": "HERO", "set": "BATTLEGROUNDS"},
            {"id": "CS2_001", "dbfId": 1234, "name": "Goldshire Footman", "type": "MINION", "set": "CORE"}
        ]"#;

        db.parse_cards_json(json).expect("parse should succeed");

        assert!(db.is_loaded());
        assert_eq!(db.len(), 2);

        // Test CardID lookup
        let millhouse = db.get_by_card_id("TB_BaconShop_HERO_01");
        assert!(millhouse.is_some());
        assert_eq!(millhouse.unwrap().name, "Millhouse Manastorm");
        assert_eq!(millhouse.unwrap().dbf_id, 56550);

        // Test DBF ID lookup
        let footman = db.get_by_dbf_id(1234);
        assert!(footman.is_some());
        assert_eq!(footman.unwrap().name, "Goldshire Footman");

        // Test conversions
        assert_eq!(db.card_id_to_dbf_id("TB_BaconShop_HERO_01"), Some(56550));
        assert_eq!(db.dbf_id_to_card_id(1234), Some("CS2_001"));

        // Test hero name lookup
        assert_eq!(
            db.hero_name("TB_BaconShop_HERO_01"),
            Some("Millhouse Manastorm")
        );
        assert!(db.hero_name("CS2_001").is_none()); // Not a hero

        // Test BG heroes
        let bg_heroes: Vec<_> = db.bg_heroes().collect();
        assert_eq!(bg_heroes.len(), 1);
        assert_eq!(bg_heroes[0].name, "Millhouse Manastorm");
    }

    #[test]
    fn test_card_database_error_display() {
        let err = CardDatabaseError::NetworkError("timeout".to_string());
        assert_eq!(err.to_string(), "Network error: timeout");

        let err = CardDatabaseError::IoError("permission denied".to_string());
        assert_eq!(err.to_string(), "I/O error: permission denied");

        let err = CardDatabaseError::ParseError("invalid json".to_string());
        assert_eq!(err.to_string(), "Parse error: invalid json");
    }

    #[test]
    fn test_card_database_empty_json() {
        let mut db = CardDatabase::with_data_dir(PathBuf::from("/tmp/test"));
        let result = db.parse_cards_json("[]");
        assert!(result.is_err());
    }

    #[test]
    fn test_card_database_invalid_json() {
        let mut db = CardDatabase::with_data_dir(PathBuf::from("/tmp/test"));
        let result = db.parse_cards_json("not valid json");
        assert!(result.is_err());
    }

    #[test]
    fn local_names_keep_the_english_text_for_logic() {
        let mut db = CardDatabase::with_data_dir(PathBuf::from("/nonexistent"));
        db.load_from_json_str(r#"[{"id":"X","dbfId":7,"name":"Rat","text":"Taunt"},{"id":"Y","dbfId":8,"name":"Cat"}]"#)
            .unwrap();
        db.apply_local(serde_json::from_str(r#"[{"id":"X","name":"Rat d’égout","text":"Provocation"}]"#).unwrap());
        for card in [db.get_by_card_id("X").unwrap(), db.get_by_dbf_id(7).unwrap()] {
            assert_eq!(card.name, "Rat d’égout");
            assert_eq!(card.text.as_deref(), Some("Taunt"));
            assert_eq!(card.display_text(), "Provocation");
        }
        assert_eq!(db.get_by_card_id("Y").unwrap().name, "Cat");
    }
}
