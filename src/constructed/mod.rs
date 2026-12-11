//! Pure Constructed (Standard / Wild / Twist / Arena) deck tracking engine.
//!
//! Architecture ported from Cairn (MIT) to idiomatic, zero-GTK Rust so the entire
//! tracking engine can be unit- and replay-tested headlessly.

pub mod deck_view;
pub mod decks_log;
pub mod deckstring;
pub mod edge_cases;
pub mod effects;
pub mod history;
pub mod hsguru;
pub mod hsmonk;
pub mod power_log;
pub mod secrets;
pub mod state;

use std::collections::{HashMap, HashSet};

use chrono::Utc;

use crate::constructed::deck_view::{
    ConstructedView, compute_deck_view, identify_deck_from_library, pick_queued_deck,
};
use crate::constructed::decks_log::{DecksLogEvent, DecksLogParser, PlayerDeck, QueueEvent};
use crate::constructed::deckstring::extract_deckstring;
use crate::constructed::edge_cases::archetypes::{
    ReferenceArchetype, detect_archetype, pretty_class_name,
};
use crate::constructed::edge_cases::counters::{ConstructedCounter, compute_counters};
use crate::constructed::edge_cases::pools::{PoolEntry, pool_for};
use crate::constructed::history::{
    ConstructedHistoryStore, DeckProgressStats, DeckSummary, MatchRecord, MatchResult,
};
use crate::constructed::hsguru::{DeckDiff, ResolvedHsGuruDeck, compare_decklists};
use crate::constructed::hsmonk::{
    ArchetypeMatch, MulliganOverlayData, build_mulligan_card_displays, is_wild_deckstring,
    normalize_class_key, normalize_tab_key,
};
use crate::constructed::power_log::{PowerEvent, PowerLogParser};
use crate::constructed::secrets::{SecretCandidate, opponent_secret_candidates};
use crate::constructed::state::{ConstructedEngine, ConstructedGame, learn_own_account, round_number};
use crate::core::mode::GameMode;
use crate::data::cards::CardDatabase;

/// Complete, UI-ready Constructed snapshot sent from the background runtime to GTK4.
#[derive(Debug, Clone, Default)]
pub struct ConstructedSnapshot {
    pub active: bool,
    /// True when previewing a selected deck on the Play screen before queueing.
    pub preview: bool,
    pub mode: GameMode,
    pub turn_round: i32,
    pub turn_seconds: Option<u64>,
    pub spectated: bool,
    pub view: ConstructedView,
    pub secrets: Vec<SecretCandidate>,
    pub counters: Vec<ConstructedCounter>,
    pub opponent_archetype: String,
    pub opponent_class_display: String,
    pub player_class_display: String,
    /// Hero card ID for rendering the player's hero portrait in the deck header.
    pub player_hero_card_id: String,
    /// Hero card ID for rendering the opponent's hero portrait in the opponent header.
    pub opponent_hero_card_id: String,
    pub deck_source: String,
    /// Active Blizzard deckstring (`AAE...`) when detected or imported.
    pub deckstring: String,
    /// Historical winrate, net score, streak, and matchup stats for the active deck.
    pub deck_stats: Option<DeckProgressStats>,
    /// All tracked Constructed decks from SQLite history (most recent first).
    pub all_decks: Vec<DeckSummary>,
    /// Card-by-card comparison against an imported HSGuru / reference decklist.
    pub hsguru_diff: Option<DeckDiff>,
    /// Short status/error line for HSGuru comparison requests.
    pub hsguru_status: Option<String>,
    /// Hover pools indexed by `card_id` for the local player's deck/hand cards.
    pub hover_pools: Vec<(String, String, Vec<PoolEntry>)>,
    /// Live HSMonk mulligan winrates for the opening-hand cards during the mulligan phase.
    pub mulligan: MulliganOverlayData,
}

/// Stateful facade coordinating `Power.log`, `Decks.log`, manual deck overrides,
/// secret cross-offs, SQLite match history, HSGuru deck diffing, HSMonk mulligan
/// stats, and mode detection.
#[derive(Debug)]
pub struct ConstructedTracker {
    power_parser: PowerLogParser,
    engine: ConstructedEngine,
    decks_parser: DecksLogParser,
    deck_library: Vec<PlayerDeck>,
    queue_events: Vec<QueueEvent>,
    manual_deck: Option<PlayerDeck>,
    reference_archetypes: Vec<ReferenceArchetype>,
    manually_ruled_out_secrets: HashSet<String>,
    own_account: Option<String>,
    current_mode: GameMode,
    history: Option<ConstructedHistoryStore>,
    recorded_match_keys: HashSet<String>,
    hsguru_reference: Option<ResolvedHsGuruDeck>,
    hsguru_diff: Option<DeckDiff>,
    hsguru_status: Option<String>,
    hsmonk_deck_key: Option<(String, bool)>,
    hsmonk_candidates: Vec<ArchetypeMatch>,
    hsmonk_selected_idx: usize,
    hsmonk_use_matchup: bool,
    hsmonk_fetching: bool,
    hsmonk_status: Option<String>,
}

impl Default for ConstructedTracker {
    fn default() -> Self {
        Self {
            power_parser: PowerLogParser::default(),
            engine: ConstructedEngine::default(),
            decks_parser: DecksLogParser::default(),
            deck_library: Vec::new(),
            queue_events: Vec::new(),
            manual_deck: None,
            reference_archetypes: Vec::new(),
            manually_ruled_out_secrets: HashSet::new(),
            own_account: None,
            current_mode: GameMode::default(),
            history: None,
            recorded_match_keys: HashSet::new(),
            hsguru_reference: None,
            hsguru_diff: None,
            hsguru_status: None,
            hsmonk_deck_key: None,
            hsmonk_candidates: Vec::new(),
            hsmonk_selected_idx: 0,
            hsmonk_use_matchup: true,
            hsmonk_fetching: false,
            hsmonk_status: None,
        }
    }
}

impl ConstructedTracker {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Attach a custom [`ConstructedHistoryStore`] (used in tests or custom setups).
    pub fn set_history_store(&mut self, store: ConstructedHistoryStore) {
        self.history = Some(store);
    }

    /// Open and attach the default on-disk SQLite history store
    /// (`~/bglnx-tracker/constructed_history.db`).
    pub fn open_default_history(&mut self) {
        let path = ConstructedHistoryStore::default_path();
        match ConstructedHistoryStore::open(&path) {
            Ok(store) => {
                tracing::info!("Constructed match history DB opened: {:?}", path);
                self.history = Some(store);
            }
            Err(e) => {
                tracing::warn!("Failed to open Constructed match history DB {:?}: {e}", path);
            }
        }
    }

    /// Apply a resolved HSGuru / reference decklist and compute a card-by-card diff
    /// against the currently active deck.
    pub fn apply_hsguru_reference(
        &mut self,
        resolved: ResolvedHsGuruDeck,
        db: &CardDatabase,
    ) -> Result<(), String> {
        let your_code = self.active_deckstring(db).unwrap_or_default();
        let diff = compare_decklists(&your_code, &resolved, db)?;
        self.hsguru_reference = Some(resolved);
        self.hsguru_diff = Some(diff);
        self.hsguru_status = None;
        Ok(())
    }

    /// Set a short transient status/error message for HSGuru lookup feedback.
    pub fn set_hsguru_status(&mut self, status: Option<String>) {
        self.hsguru_status = status;
    }

    /// Clear any active HSGuru comparison diff and status banner.
    pub fn clear_hsguru_diff(&mut self) {
        self.hsguru_reference = None;
        self.hsguru_diff = None;
        self.hsguru_status = None;
    }

    /// Return `(deckstring, card_id_counts, class_key, is_wild)` if HSMonk mulligan
    /// stats should be fetched for the currently queued/active Constructed deck.
    #[must_use]
    pub fn pending_hsmonk_fetch(
        &self,
        db: &CardDatabase,
        force: bool,
    ) -> Option<(String, HashMap<String, u32>, String, bool)> {
        // Resolve from active match first, else most recently queued deck in Decks.log
        let (deckstring, class_hint, is_wild) = if let Some(game) = self.engine.current_game() {
            if game.is_deckless_mode() || !self.current_mode.is_constructed() {
                return None;
            }
            let own = self.own_account.as_deref();
            let (active_deck, _) = self.resolve_active_deck(game, db, own);
            let code = active_deck.map(|d| d.deckstring.clone()).unwrap_or_default();
            if code.is_empty() {
                return None;
            }
            let wild = match &self.current_mode {
                GameMode::Constructed { format_type, .. } => format_type == "FT_WILD",
                _ => is_wild_deckstring(&code),
            };
            let view = compute_deck_view(game, active_deck, db, own);
            (code, view.player_class, wild)
        } else if let Some(ev) = self.queue_events.last() {
            let code = ev.deck.deckstring.clone();
            if code.is_empty() {
                return None;
            }
            let wild = is_wild_deckstring(&code);
            (code, String::new(), wild)
        } else {
            return None;
        };

        let key = (deckstring.clone(), is_wild);
        if !force && self.hsmonk_deck_key.as_ref() == Some(&key) {
            return None;
        }

        let (card_ids, inferred_class) = decode_deck_cards_and_class(&deckstring, db);
        let class_key = normalize_class_key(if !class_hint.is_empty() {
            &class_hint
        } else {
            &inferred_class
        });
        if class_key.is_empty() {
            return None;
        }

        Some((deckstring, card_ids, class_key, is_wild))
    }

    /// Return HSMonk fetch params for a selected Play-screen preview deck (pre-warms cache before queueing).
    #[must_use]
    pub fn pending_hsmonk_fetch_for_deck_id(
        &self,
        deck_id: i64,
        db: &CardDatabase,
    ) -> Option<(String, HashMap<String, u32>, String, bool)> {
        let deck = self
            .deck_library
            .iter()
            .find(|d| d.deck_id == Some(deck_id))?;
        let code = deck.deckstring.clone();
        if code.is_empty() {
            return None;
        }
        let is_wild = is_wild_deckstring(&code);
        let key = (code.clone(), is_wild);
        if self.hsmonk_deck_key.as_ref() == Some(&key) {
            return None;
        }
        let (card_ids, inferred_class) = decode_deck_cards_and_class(&code, db);
        let class_key = normalize_class_key(&inferred_class);
        if class_key.is_empty() {
            return None;
        }
        Some((code, card_ids, class_key, is_wild))
    }

    /// Mark an HSMonk fetch as in-flight for `(deckstring, is_wild)`.
    pub fn set_hsmonk_fetching(&mut self, deckstring: String, is_wild: bool) {
        let key = (deckstring, is_wild);
        if self.hsmonk_deck_key.as_ref() != Some(&key) {
            self.hsmonk_candidates.clear();
            self.hsmonk_selected_idx = 0;
        }
        self.hsmonk_deck_key = Some(key);
        self.hsmonk_fetching = true;
        self.hsmonk_status = Some("Loading HSMonk stats...".to_string());
    }

    /// Store the completed HSMonk archetype match list for `(deckstring, is_wild)`.
    pub fn apply_hsmonk_result(
        &mut self,
        deckstring: String,
        is_wild: bool,
        res: Result<Vec<ArchetypeMatch>, String>,
    ) {
        if self.hsmonk_deck_key.as_ref() != Some(&(deckstring, is_wild)) {
            // Stale fetch from an older deck; ignore
            return;
        }
        self.hsmonk_fetching = false;
        match res {
            Ok(matches) => {
                self.hsmonk_candidates = matches;
                self.hsmonk_selected_idx = 0;
                self.hsmonk_status = if self.hsmonk_candidates.is_empty() {
                    Some("No HSMonk archetype match".to_string())
                } else {
                    None
                };
            }
            Err(err) => {
                self.hsmonk_status = Some(err);
            }
        }
    }

    /// Toggle mulligan display between opponent-class matchup stats and All Classes.
    pub fn toggle_mulligan_matchup_mode(&mut self) {
        self.hsmonk_use_matchup = !self.hsmonk_use_matchup;
    }

    /// Cycle through ranked HSMonk archetype candidates for the active deck.
    pub fn cycle_mulligan_archetype(&mut self, delta: i32) {
        let len = self.hsmonk_candidates.len();
        if len > 1 {
            let next = (self.hsmonk_selected_idx as isize + delta as isize).rem_euclid(len as isize);
            self.hsmonk_selected_idx = next as usize;
        }
    }

    /// Record the current Constructed match into SQLite if it has completed, is
    /// not spectated, has a decided/tied result, and hasn't been recorded yet.
    /// Returns `true` when a new match row was persisted.
    pub fn record_completed_game_if_ready(&mut self, db: &CardDatabase) -> bool {
        if self.history.is_none() || !self.current_mode.is_constructed() {
            return false;
        }
        let Some(game) = self.engine.current_game() else {
            return false;
        };
        if !game.complete || game.is_deckless_mode() {
            return false;
        }
        let own = self.own_account.as_deref();
        if game.is_spectated(own) {
            return false;
        }

        let (active_deck, _) = self.resolve_active_deck(game, db, own);
        let view = compute_deck_view(game, active_deck, db, own);
        let Some(result) = MatchResult::from_playstate(&view.result) else {
            return false;
        };

        let mode_str = self.current_mode.short_badge().to_string();
        let match_key = if let Some(seed) = game.game_seed.as_deref().filter(|s| !s.is_empty()) {
            format!("seed:{seed}:{mode_str}:{}", view.opponent_name)
        } else {
            format!(
                "ts:{}:{}:{}:{}",
                game.ts.as_deref().unwrap_or(""),
                mode_str,
                view.opponent_name,
                game.turns
            )
        };
        if self.recorded_match_keys.contains(&match_key) {
            return false;
        }

        let local = game.local_player_id(own);
        let opp_id = local.and_then(|l| game.opponent_player_id(l));
        let opponent_archetype = detect_archetype(
            game,
            opp_id,
            (!view.opponent_class.is_empty()).then_some(view.opponent_class.as_str()),
            &self.reference_archetypes,
        );
        let went_first = local
            .and_then(|pid| game.player_entity.get(&pid))
            .and_then(|eid| game.entities.get(eid))
            .and_then(|e| e.tags.get("FIRST_PLAYER"))
            .map(|v| v == "1")
            .unwrap_or_else(|| {
                // Fallback: player without The Coin went first
                !game.entities.values().any(|e| {
                    e.controller() == local && e.card_id.as_deref() == Some("GAME_005")
                })
            });

        let rec = MatchRecord {
            match_key: match_key.clone(),
            played_at: Utc::now(),
            mode: mode_str,
            deck_name: if view.deck_name.is_empty() {
                if view.player_class.is_empty() {
                    "Unknown Deck".to_string()
                } else {
                    format!("{} Deck", pretty_class_name(&view.player_class))
                }
            } else {
                view.deck_name.clone()
            },
            deckstring: active_deck.map(|d| d.deckstring.clone()).unwrap_or_default(),
            player_class: pretty_class_name(&view.player_class).to_string(),
            opponent_name: view.opponent_name.clone(),
            opponent_class: pretty_class_name(&view.opponent_class).to_string(),
            opponent_archetype,
            result,
            went_first,
            turns: round_number(game.turns),
            conceded: !game.conceded_by.is_empty(),
        };

        self.recorded_match_keys.insert(match_key);
        if let Some(ref store) = self.history {
            match store.record_match(&rec) {
                Ok(inserted) => {
                    if inserted {
                        tracing::info!(
                            "Recorded Constructed match: {} ({}) vs {} [{}] — {}",
                            rec.deck_name,
                            rec.mode,
                            rec.opponent_class,
                            rec.opponent_name,
                            rec.result.as_str()
                        );
                    }
                    return inserted;
                }
                Err(e) => {
                    tracing::warn!("Failed to persist Constructed match: {e}");
                }
            }
        }
        false
    }

    /// Build a pre-game preview snapshot for a selected deck on the Hearthstone
    /// Play screen (matches `deck_id` against `Decks.log` library + SQLite stats).
    #[must_use]
    pub fn preview_deck_snapshot(
        &self,
        deck_id: i64,
        db: &CardDatabase,
    ) -> Option<ConstructedSnapshot> {
        let deck = self
            .deck_library
            .iter()
            .find(|d| d.deck_id == Some(deck_id))?;
        let decoded = crate::constructed::deckstring::decode_deckstring(&deck.deckstring).ok()?;

        let mut rows = Vec::new();
        let mut remaining_total = 0u32;
        for &(dbf_id, count) in &decoded.cards {
            remaining_total += count;
            if let Some(info) = db.get_by_dbf_id(dbf_id) {
                rows.push(crate::constructed::deck_view::DeckCardRow {
                    dbf_id,
                    name: info.name.clone(),
                    cost: info.cost.unwrap_or(0),
                    total: count,
                    remaining: count,
                    card_id: info.card_id.clone(),
                    rarity: info.rarity.clone(),
                    gift: false,
                    origin: String::new(),
                });
            } else {
                rows.push(crate::constructed::deck_view::DeckCardRow {
                    dbf_id,
                    name: format!("Card #{dbf_id}"),
                    cost: 0,
                    total: count,
                    remaining: count,
                    card_id: String::new(),
                    rarity: String::new(),
                    gift: false,
                    origin: String::new(),
                });
            }
        }
        rows.sort_by(|a, b| a.cost.cmp(&b.cost).then_with(|| a.name.cmp(&b.name)));

        let (player_class, player_hero_card_id) = decoded
            .heroes
            .first()
            .and_then(|&hid| db.get_by_dbf_id(hid))
            .map(|c| (c.card_class.clone(), c.card_id.clone()))
            .unwrap_or_default();
        let player_hero_card_id = if player_hero_card_id.is_empty() {
            default_hero_card_id_for_class(&player_class).to_string()
        } else {
            player_hero_card_id
        };

        let format_type = match decoded.format {
            crate::constructed::deckstring::DeckFormat::Wild => "FT_WILD",
            crate::constructed::deckstring::DeckFormat::Classic => "FT_CLASSIC",
            crate::constructed::deckstring::DeckFormat::Twist => "FT_TWIST",
            _ => "FT_STANDARD",
        };
        let mode = GameMode::Constructed {
            game_type: "GT_RANKED".to_string(),
            format_type: format_type.to_string(),
        };

        let (deck_stats, all_decks) = if let Some(ref store) = self.history {
            let stats = store.stats_for_deck(&deck.deckstring, &deck.name).ok();
            let summaries = store.all_deck_summaries().unwrap_or_default();
            (stats, summaries)
        } else {
            (None, Vec::new())
        };

        let view = ConstructedView {
            deck_name: deck.name.clone(),
            player_class: player_class.clone(),
            rows,
            remaining_total,
            ..Default::default()
        };

        Some(ConstructedSnapshot {
            active: true,
            preview: true,
            mode,
            player_class_display: pretty_class_name(&player_class).to_string(),
            player_hero_card_id,
            view,
            deck_source: "Play Screen Preview".to_string(),
            deckstring: deck.deckstring.clone(),
            deck_stats,
            all_decks,
            ..Default::default()
        })
    }

    fn resolve_active_deck<'a>(
        &'a self,
        game: &ConstructedGame,
        db: &CardDatabase,
        own: Option<&str>,
    ) -> (Option<&'a PlayerDeck>, &'static str) {
        if let Some(ref manual) = self.manual_deck {
            (Some(manual), "manual")
        } else if let Some(queued) = pick_queued_deck(&self.queue_events, game) {
            (Some(queued), "Decks.log queue")
        } else if let Some(matched) = identify_deck_from_library(game, &self.deck_library, db, own)
        {
            (Some(matched), "Decks.log library")
        } else {
            (None, "none")
        }
    }

    fn active_deckstring(&self, db: &CardDatabase) -> Option<String> {
        let game = self.engine.current_game()?;
        let (deck, _) = self.resolve_active_deck(game, db, self.own_account.as_deref());
        deck.map(|d| d.deckstring.clone())
    }

    #[must_use]
    pub fn current_mode(&self) -> &GameMode {
        &self.current_mode
    }

    #[must_use]
    pub fn current_game(&self) -> Option<&ConstructedGame> {
        self.engine.current_game()
    }

    /// Feed a raw `Power.log` line; returns `true` if a Constructed state change occurred
    /// or the detected [`GameMode`] changed.
    pub fn feed_power_line(&mut self, line: &str) -> bool {
        let events = self.power_parser.feed(line);
        if events.is_empty() {
            return false;
        }
        let mut changed = false;
        for ev in events {
            match &ev {
                PowerEvent::CreateGame { .. } => {
                    self.current_mode = GameMode::None;
                    self.manually_ruled_out_secrets.clear();
                    self.hsmonk_use_matchup = true;
                    changed = true;
                }
                PowerEvent::GameInfo { key, value } => {
                    if key == "GameType" {
                        let fmt = self
                            .engine
                            .current_game()
                            .and_then(|g| g.format_type.as_deref());
                        self.current_mode = GameMode::from_game_type(value, fmt);
                        changed = true;
                    } else if key == "FormatType" {
                        self.current_mode.set_format_type(value);
                        changed = true;
                    }
                }
                _ => {
                    if !self.current_mode.is_battlegrounds() {
                        changed = true;
                    }
                }
            }
            self.engine.apply(ev);
        }

        if let Some(acc) = learn_own_account(&self.engine.games, 3) {
            self.own_account = Some(acc);
        }
        changed
    }

    /// Feed a raw `Decks.log` line (captures both library decks and queue events).
    pub fn feed_decks_line(&mut self, line: &str) -> bool {
        match self.decks_parser.feed(line) {
            Some(DecksLogEvent::DeckReceived(deck)) => {
                self.upsert_library_deck(deck);
                true
            }
            Some(DecksLogEvent::Queued(ev)) => {
                self.upsert_library_deck(ev.deck.clone());
                self.queue_events.push(ev);
                // Clear stale manual override when the player queues a fresh deck
                self.manual_deck = None;
                true
            }
            None => false,
        }
    }

    /// Pre-load an existing `Decks.log` file at startup or session rotation.
    pub fn load_decks_log_text(&mut self, text: &str) {
        for line in text.lines() {
            self.feed_decks_line(line);
        }
    }

    /// Set a manually pasted deckstring (e.g. from the UI deck import popover).
    pub fn set_manual_deck_from_text(&mut self, input: &str) -> Option<PlayerDeck> {
        let (name, code) = extract_deckstring(input)?;
        let deck = PlayerDeck {
            name: name.unwrap_or_else(|| "Imported Deck".to_string()),
            deck_id: None,
            deckstring: code,
        };
        self.manual_deck = Some(deck.clone());
        Some(deck)
    }

    /// Add a reference opponent archetype decklist from pasted deckstring text.
    pub fn add_reference_archetype_from_text(
        &mut self,
        input: &str,
        db: &CardDatabase,
    ) -> Option<String> {
        let (name, code) = extract_deckstring(input)?;
        let label = name.unwrap_or_else(|| "Custom List".to_string());
        let arch = ReferenceArchetype::from_deckstring(label.clone(), &code, db)?;
        self.reference_archetypes.push(arch);
        Some(label)
    }

    /// Toggle manual cross-off for an opponent secret candidate.
    pub fn toggle_secret_ruled_out(&mut self, card_id: &str) {
        if !self.manually_ruled_out_secrets.remove(card_id) {
            self.manually_ruled_out_secrets.insert(card_id.to_string());
        }
    }

    fn upsert_library_deck(&mut self, deck: PlayerDeck) {
        if let Some(id) = deck.deck_id {
            if let Some(existing) = self.deck_library.iter_mut().find(|d| d.deck_id == Some(id)) {
                *existing = deck;
                return;
            }
        } else if let Some(existing) = self
            .deck_library
            .iter_mut()
            .find(|d| d.deckstring == deck.deckstring)
        {
            *existing = deck;
            return;
        }
        self.deck_library.push(deck);
    }

    /// Build a complete, immutable [`ConstructedSnapshot`] for the GTK4 overlay.
    #[must_use]
    pub fn snapshot(&self, db: &CardDatabase) -> ConstructedSnapshot {
        let Some(game) = self.engine.current_game() else {
            return ConstructedSnapshot {
                mode: self.current_mode.clone(),
                ..Default::default()
            };
        };

        if game.is_deckless_mode() || !self.current_mode.is_constructed() {
            return ConstructedSnapshot {
                active: false,
                mode: self.current_mode.clone(),
                ..Default::default()
            };
        }

        let own = self.own_account.as_deref();
        let spectated = game.is_spectated(own);

        let (active_deck, deck_source) = self.resolve_active_deck(game, db, own);
        let deckstring = active_deck.map(|d| d.deckstring.clone()).unwrap_or_default();

        let view = compute_deck_view(game, active_deck, db, own);
        let local = game.local_player_id(own);
        let opp_id = local.and_then(|l| game.opponent_player_id(l));
        let secrets = opponent_secret_candidates(game, db, local, &self.manually_ruled_out_secrets);
        let counters = compute_counters(game, &view, db, own);
        let opponent_archetype = detect_archetype(
            game,
            opp_id,
            (!view.opponent_class.is_empty()).then_some(view.opponent_class.as_str()),
            &self.reference_archetypes,
        );

        let mut hover_pools = Vec::new();
        for cid in ["EDR_891", "EDR_892", "MIS_102"] {
            if let Some((label, entries)) = pool_for(game, db, cid, local) {
                if !entries.is_empty() {
                    hover_pools.push((cid.to_string(), label.to_string(), entries));
                }
            }
        }

        let (deck_stats, all_decks) = if let Some(ref store) = self.history {
            let stats = store.stats_for_deck(&deckstring, &view.deck_name).ok();
            let summaries = store.all_deck_summaries().unwrap_or_default();
            (stats, summaries)
        } else {
            (None, Vec::new())
        };

        let hsguru_diff = if let Some(ref reference) = self.hsguru_reference {
            compare_decklists(&deckstring, reference, db)
                .ok()
                .or_else(|| self.hsguru_diff.clone())
        } else {
            self.hsguru_diff.clone()
        };

        let player_hero_card_id = find_hero_card_id(game, local)
            .or_else(|| {
                crate::constructed::deckstring::decode_deckstring(&deckstring)
                    .ok()
                    .and_then(|d| d.heroes.first().copied())
                    .and_then(|hid| db.get_by_dbf_id(hid))
                    .map(|c| c.card_id.clone())
            })
            .unwrap_or_else(|| default_hero_card_id_for_class(&view.player_class).to_string());
        let opponent_hero_card_id = find_hero_card_id(game, opp_id)
            .unwrap_or_else(|| default_hero_card_id_for_class(&view.opponent_class).to_string());

        let mulligan = self.build_mulligan_overlay(game, &view, db, own);

        ConstructedSnapshot {
            active: !game.complete,
            preview: false,
            mode: self.current_mode.clone(),
            turn_round: round_number(game.turns),
            turn_seconds: game.turn_seconds(),
            spectated,
            opponent_class_display: pretty_class_name(&view.opponent_class).to_string(),
            player_class_display: pretty_class_name(&view.player_class).to_string(),
            player_hero_card_id,
            opponent_hero_card_id,
            view,
            secrets,
            counters,
            opponent_archetype,
            deck_source: deck_source.to_string(),
            deckstring,
            deck_stats,
            all_decks,
            hsguru_diff,
            hsguru_status: self.hsguru_status.clone(),
            hover_pools,
            mulligan,
        }
    }

    fn build_mulligan_overlay(
        &self,
        game: &ConstructedGame,
        view: &ConstructedView,
        db: &CardDatabase,
        own: Option<&str>,
    ) -> MulliganOverlayData {
        let active = !game.is_spectated(own) && game.is_local_mulligan_active(own);
        if !active {
            return MulliganOverlayData::default();
        }

        let raw_cards = game.local_mulligan_cards(own);
        if raw_cards.is_empty() && !self.hsmonk_fetching {
            return MulliganOverlayData::default();
        }

        let offered: Vec<(i32, String, String)> = raw_cards
            .into_iter()
            .map(|(eid, cid)| {
                let name = db
                    .get_by_card_id(&cid)
                    .map(|c| c.name.clone())
                    .unwrap_or_else(|| cid.clone());
                (eid, cid, name)
            })
            .collect();

        let opp_tab_key = normalize_tab_key(&view.opponent_class);
        let opp_display = pretty_class_name(&view.opponent_class).to_string();
        let current = self.hsmonk_candidates.get(self.hsmonk_selected_idx);
        let arch = current.map(|c| &c.archetype);

        let (cards, has_opponent_tab, base_wr_pct) =
            build_mulligan_card_displays(&offered, arch, &opp_tab_key, self.hsmonk_use_matchup);

        MulliganOverlayData {
            active: true,
            fetching: self.hsmonk_fetching,
            status: self.hsmonk_status.clone(),
            archetype_name: arch.map(|a| a.display_name.clone()).unwrap_or_default(),
            match_pct: current
                .map(|c| (c.score * 100.0).round() as u32)
                .unwrap_or(0),
            candidate_count: self.hsmonk_candidates.len(),
            selected_candidate: self.hsmonk_selected_idx,
            opponent_class_key: opp_tab_key,
            opponent_class_display: opp_display,
            use_matchup_mode: self.hsmonk_use_matchup,
            has_opponent_tab,
            base_wr_pct,
            cards,
        }
    }
}

fn decode_deck_cards_and_class(
    deckstring: &str,
    db: &CardDatabase,
) -> (HashMap<String, u32>, String) {
    let mut card_ids = HashMap::new();
    let mut class = String::new();
    if let Ok(decoded) = crate::constructed::deckstring::decode_deckstring(deckstring) {
        if let Some(&hero_dbf) = decoded.heroes.first() {
            if let Some(hero) = db.get_by_dbf_id(hero_dbf) {
                class = hero.card_class.clone();
            }
        }
        for (dbf, count) in decoded.cards {
            if let Some(info) = db.get_by_dbf_id(dbf) {
                if !info.card_id.is_empty() {
                    *card_ids.entry(info.card_id.clone()).or_insert(0) += count;
                }
            }
        }
    }
    (card_ids, class)
}

fn find_hero_card_id(game: &ConstructedGame, player_id: Option<i32>) -> Option<String> {
    let pid = player_id?;
    game.entities
        .values()
        .filter(|e| {
            e.controller() == Some(pid)
                && e.zone() == Some("PLAY")
                && e.tags
                    .get("CARDTYPE")
                    .is_some_and(|v| v == "HERO" || v == "3")
        })
        .filter_map(|e| e.card_id.as_ref().filter(|c| !c.is_empty()).cloned())
        .next()
}

/// Default classic Hearthstone hero card ID for a class (used when a skin card ID is unknown).
#[must_use]
pub fn default_hero_card_id_for_class(class: &str) -> &'static str {
    match class.trim().to_ascii_uppercase().as_str() {
        "WARRIOR" => "HERO_01",
        "SHAMAN" => "HERO_02",
        "ROGUE" => "HERO_03",
        "PALADIN" => "HERO_04",
        "HUNTER" => "HERO_05",
        "DRUID" => "HERO_06",
        "WARLOCK" => "HERO_07",
        "MAGE" => "HERO_08",
        "PRIEST" => "HERO_09",
        "DEMONHUNTER" | "DEMON_HUNTER" | "DEMON HUNTER" => "HERO_10",
        "DEATHKNIGHT" | "DEATH_KNIGHT" | "DEATH KNIGHT" => "HERO_11",
        _ => "",
    }
}
