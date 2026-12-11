//! Constructed game state machine: `PowerEvent` stream -> reconstructed games.
//!
//! Ported from Cairn's `game_state.py` (MIT), preserving:
//! - Reconnect deduplication via `GAME_SEED`
//! - `CREATOR` -> `DISPLAYED_CREATOR` fallback (essential for Azalina / Thief Priest)
//! - Exact hand arrival turn (`hand_turn`, `hand_from_mulligan`)
//! - `revealed_in_deck` persistence
//! - `UNKNOWN HUMAN PLAYER` live BattleTag recovery
//! - Spectator mode detection via `GameAccountId.lo`
//! - Sphere of Sapience (`SCH_259`) bottom-of-deck tracking

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::constructed::power_log::{
    DECKLESS_MODE_PREFIXES, EntityDef, EntityDefKind, EntityRef, PowerEvent, parse_file,
};

/// Sphere of Sapience (`SCH_259`): slides top card to bottom of deck on trigger durability loss.
pub const SPHERE_CARD_ID: &str = "SCH_259";

pub const ZONE_DECK: &str = "DECK";
pub const ZONE_HAND: &str = "HAND";
pub const ZONE_PLAY: &str = "PLAY";
pub const ZONE_GRAVEYARD: &str = "GRAVEYARD";
pub const ZONE_SECRET: &str = "SECRET";
pub const ZONE_SETASIDE: &str = "SETASIDE";

/// Convert Hearthstone's raw `TURN` tag (which increments on each player's turn)
/// to the human-facing round/mana number (`1, 2 -> 1`, `3, 4 -> 2`, ...).
#[must_use]
pub fn round_number(turn: i32) -> i32 {
    (turn + 1) / 2
}

/// Parse `HH:MM:SS.fffffff` into seconds since midnight.
#[must_use]
pub fn ts_seconds(ts: &str) -> f64 {
    let mut parts = ts.splitn(3, ':');
    let (Some(h), Some(m), Some(s)) = (parts.next(), parts.next(), parts.next()) else {
        return 0.0;
    };
    let Ok(h) = h.parse::<f64>() else { return 0.0 };
    let Ok(m) = m.parse::<f64>() else { return 0.0 };
    let Ok(s) = s.parse::<f64>() else { return 0.0 };
    h * 3600.0 + m * 60.0 + s
}

/// Elapsed seconds between two log timestamps (handles midnight wrap).
#[must_use]
pub fn elapsed_seconds(start: &str, end: &str) -> f64 {
    let delta = ts_seconds(end) - ts_seconds(start);
    if delta < 0.0 {
        delta + 86400.0
    } else {
        delta
    }
}

/// A single entity in a Constructed match.
#[derive(Debug, Clone, Default)]
pub struct ConstructedEntity {
    pub entity_id: i32,
    pub card_id: Option<String>,
    pub name: Option<String>,
    pub tags: HashMap<String, String>,
    /// Raw Hearthstone turn when the entity entered its controller's hand.
    pub hand_turn: Option<i32>,
    /// Whether the entity entered hand during mulligan.
    pub hand_from_mulligan: bool,
    /// True once identity was known while in `DECK` (kept even after leaving deck).
    pub revealed_in_deck: bool,
}

impl ConstructedEntity {
    #[must_use]
    pub fn zone(&self) -> Option<&str> {
        self.tags.get("ZONE").map(String::as_str)
    }

    #[must_use]
    pub fn controller(&self) -> Option<i32> {
        self.tags.get("CONTROLLER").and_then(|v| v.parse().ok())
    }

    #[must_use]
    pub fn int_tag(&self, tag: &str) -> i32 {
        self.tags
            .get(tag)
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(0)
    }

    #[must_use]
    pub fn int_tag_or(&self, tag: &str, default: i32) -> i32 {
        self.tags
            .get(tag)
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(default)
    }

    /// Creator entity ID via `CREATOR` or fallback `DISPLAYED_CREATOR`.
    #[must_use]
    pub fn creator_entity_id(&self) -> Option<i32> {
        for tag in ["CREATOR", "DISPLAYED_CREATOR"] {
            if let Some(raw) = self.tags.get(tag) {
                if let Ok(id) = raw.parse::<i32>() {
                    if id != 0 {
                        return Some(id);
                    }
                }
            }
        }
        None
    }
}

/// High-level Constructed events emitted into `ConstructedGame::events`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConstructedEvent {
    Draw {
        player_id: Option<i32>,
        entity_id: i32,
        card_id: Option<String>,
        during_mulligan: bool,
        turn: i32,
    },
    Play {
        player_id: Option<i32>,
        entity_id: i32,
        card_id: Option<String>,
        turn: i32,
    },
    DeckEntry {
        player_id: Option<i32>,
        entity_id: i32,
        card_id: Option<String>,
        creator_card_id: Option<String>,
        created: bool,
        during_mulligan: bool,
        source_card_id: Option<String>,
    },
    DeckBottom {
        player_id: Option<i32>,
        entity_id: i32,
        card_id: Option<String>,
        source_card_id: String,
    },
    DeckShuffle {
        player_id: i32,
    },
    Death {
        player_id: Option<i32>,
        entity_id: i32,
        card_id: Option<String>,
        turn: i32,
    },
    DeckLeave {
        player_id: Option<i32>,
        entity_id: i32,
        card_id: Option<String>,
        to_zone: String,
    },
}

/// Reconstructed state of a single Constructed game.
#[derive(Debug, Clone, Default)]
pub struct ConstructedGame {
    pub ts: Option<String>,
    pub last_ts: Option<String>,
    pub game_seed: Option<String>,
    pub game_type: Option<String>,
    pub format_type: Option<String>,
    pub player_names: HashMap<i32, String>,
    pub player_entity: HashMap<i32, i32>,
    pub player_accounts: HashMap<i32, String>,
    pub results: HashMap<String, String>,
    pub conceded_by: String,
    pub conceded_turn: i32,
    pub entities: HashMap<i32, ConstructedEntity>,
    pub events: Vec<ConstructedEvent>,
    pub turns: i32,
    pub complete: bool,
    pub current_player: Option<i32>,
    pub turn_started_ts: Option<String>,
    pub time_by_player: HashMap<i32, f64>,
    pub(crate) initial_deck_ids: HashSet<i32>,
    pub(crate) mulligan_done: bool,
    /// Per-player `MULLIGAN_STATE` tag (`INPUT`, `DEALING`, `WAITING`, `DONE`).
    pub mulligan_state_by_player: HashMap<i32, String>,
    /// Ordered entity IDs offered during `ChoiceType=MULLIGAN`, keyed by player ID.
    pub mulligan_choice_entities: HashMap<i32, Vec<i32>>,
    /// Set immediately on `GameState.SendChoices() - ... ChoiceType=MULLIGAN`.
    pub local_mulligan_submitted: bool,
}

impl ConstructedGame {
    #[must_use]
    pub fn accounts(&self) -> HashSet<&str> {
        self.player_accounts.values().map(String::as_str).collect()
    }

    /// True if this game is being spectated (local player's account is neither participant).
    #[must_use]
    pub fn is_spectated(&self, own_account: Option<&str>) -> bool {
        let Some(acc) = own_account else {
            return false;
        };
        if self.player_accounts.is_empty() {
            return false;
        }
        !self.player_accounts.values().any(|a| a == acc)
    }

    /// True for modes that do not use a Constructed deck (Battlegrounds, Mercenaries).
    #[must_use]
    pub fn is_deckless_mode(&self) -> bool {
        self.game_type.as_deref().is_some_and(|gt| {
            DECKLESS_MODE_PREFIXES
                .iter()
                .any(|p| gt.starts_with(p))
        })
    }

    /// Identify the local player ID (by `own_account` first, else by who has revealed draws).
    #[must_use]
    pub fn local_player_id(&self, own_account: Option<&str>) -> Option<i32> {
        if let Some(acc) = own_account {
            for (&pid, a) in &self.player_accounts {
                if a == acc {
                    return Some(pid);
                }
            }
        }
        let mut revealed: HashMap<i32, usize> = HashMap::new();
        for ev in &self.events {
            if let ConstructedEvent::Draw {
                player_id: Some(pid),
                card_id: Some(cid),
                ..
            } = ev
            {
                if !cid.is_empty() {
                    *revealed.entry(*pid).or_insert(0) += 1;
                }
            }
        }
        revealed
            .into_iter()
            .max_by_key(|&(pid, count)| (count, std::cmp::Reverse(pid)))
            .map(|(pid, _)| pid)
    }

    /// Opponent player ID given local player ID.
    #[must_use]
    pub fn opponent_player_id(&self, local: i32) -> Option<i32> {
        self.player_names
            .keys()
            .chain(self.player_entity.keys())
            .copied()
            .find(|&p| p != local)
    }

    /// True while the local player is actively choosing mulligan cards (`MULLIGAN_STATE=INPUT`).
    #[must_use]
    pub fn is_local_mulligan_active(&self, own_account: Option<&str>) -> bool {
        if self.complete
            || self.mulligan_done
            || self.local_mulligan_submitted
            || self.is_deckless_mode()
        {
            return false;
        }
        let Some(local) = self.local_player_id(own_account) else {
            return false;
        };
        if let Some(state) = self.mulligan_state_by_player.get(&local) {
            return state == "INPUT";
        }
        self.mulligan_choice_entities
            .get(&local)
            .is_some_and(|ids| !ids.is_empty())
    }

    /// Ordered left-to-right `(entity_id, card_id)` for the local player's offered mulligan cards
    /// (excluding The Coin `GAME_005`).
    #[must_use]
    pub fn local_mulligan_cards(&self, own_account: Option<&str>) -> Vec<(i32, String)> {
        let Some(local) = self.local_player_id(own_account) else {
            return Vec::new();
        };

        let mut out = Vec::new();
        if let Some(choice_ids) = self.mulligan_choice_entities.get(&local) {
            for &eid in choice_ids {
                if let Some(ent) = self.entities.get(&eid) {
                    if let Some(cid) = ent.card_id.as_deref() {
                        if !cid.is_empty() && cid != "GAME_005" {
                            out.push((eid, cid.to_string()));
                        }
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }

        // Fallback: revealed cards currently in local player's hand sorted by ZONE_POSITION
        let mut hand: Vec<(i32, i32, String)> = self
            .entities
            .values()
            .filter(|e| e.controller() == Some(local) && e.zone() == Some(ZONE_HAND))
            .filter_map(|e| {
                let cid = e.card_id.as_deref()?;
                if cid.is_empty() || cid == "GAME_005" {
                    return None;
                }
                Some((e.int_tag("ZONE_POSITION"), e.entity_id, cid.to_string()))
            })
            .collect();
        hand.sort_by_key(|&(pos, eid, _)| (pos, eid));
        hand.into_iter().map(|(_, eid, cid)| (eid, cid)).collect()
    }

    /// Match duration in seconds measured from log timestamps.
    #[must_use]
    pub fn duration_seconds(&self) -> Option<u64> {
        let (start, end) = (self.ts.as_deref()?, self.last_ts.as_deref()?);
        Some(elapsed_seconds(start, end).max(0.0) as u64)
    }

    pub fn close_turn(&mut self, ts: Option<&str>) {
        if let Some(ts) = ts {
            if let (Some(started), Some(cur)) =
                (self.turn_started_ts.as_deref(), self.current_player)
            {
                let dt = elapsed_seconds(started, ts);
                *self.time_by_player.entry(cur).or_insert(0.0) += dt;
            }
            self.turn_started_ts = Some(ts.to_string());
        }
    }

    #[must_use]
    pub fn turn_seconds(&self) -> Option<u64> {
        let (start, end) = (self.turn_started_ts.as_deref()?, self.last_ts.as_deref()?);
        Some(elapsed_seconds(start, end).max(0.0) as u64)
    }

    /// Hero card ID (`HERO_...`) for the given player.
    #[must_use]
    pub fn hero_card_id(&self, player_id: i32) -> Option<&str> {
        // Prefer active PLAY hero first, fall back to any hero entity for this player
        let mut fallback: Option<&str> = None;
        for ent in self.entities.values() {
            if let Some(cid) = ent.card_id.as_deref() {
                if cid.starts_with("HERO_")
                    && ent.tags.get("CARDTYPE").map(String::as_str) == Some("HERO")
                    && ent.controller() == Some(player_id)
                {
                    if ent.zone() == Some(ZONE_PLAY) {
                        return Some(cid);
                    }
                    fallback = Some(cid);
                }
            }
        }
        fallback
    }
}

/// Stateful engine converting [`PowerEvent`]s into [`ConstructedGame`] instances.
#[derive(Debug, Default)]
pub struct ConstructedEngine {
    pub games: Vec<ConstructedGame>,
    player_entity: HashMap<i32, i32>,
    block_depth: usize,
    /// Open blocks stack `(block_type, entity_id, card_id)`.
    blocks: Vec<(String, Option<i32>, Option<String>)>,
}

impl ConstructedEngine {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Currently active (latest) game, if any.
    #[must_use]
    pub fn current_game(&self) -> Option<&ConstructedGame> {
        self.games.last()
    }

    pub fn feed<I: IntoIterator<Item = PowerEvent>>(&mut self, events: I) {
        for ev in events {
            self.apply(ev);
        }
    }

    pub fn apply(&mut self, event: PowerEvent) {
        match event {
            PowerEvent::CreateGame { ts } => {
                let mut g = ConstructedGame::default();
                g.ts = Some(ts.clone());
                g.turn_started_ts = Some(ts);
                self.player_entity.clear();
                self.block_depth = 0;
                self.blocks.clear();
                self.games.push(g);
            }
            PowerEvent::GameInfo { key, value } => {
                if let Some(game) = self.games.last_mut() {
                    if key == "GameType" {
                        game.game_type = Some(value);
                    } else {
                        game.format_type = Some(value);
                    }
                }
            }
            PowerEvent::PlayerName { player_id, name } => {
                if let Some(game) = self.games.last_mut() {
                    game.player_names.insert(player_id, name);
                }
            }
            PowerEvent::EntityDef(ed) => {
                self.apply_entity_def(ed);
            }
            PowerEvent::TagChange {
                entity_ref,
                tag,
                value,
                ts,
            } => {
                self.apply_tag_change(&entity_ref, &tag, &value, &ts);
            }
            PowerEvent::BlockStart {
                block_type,
                entity_ref,
            } => {
                self.block_depth += 1;
                let (eid, cid) = if let Some(game) = self.games.last_mut() {
                    let resolved_id = if entity_ref.entity_id.is_some() {
                        Self::resolve_id(game, &self.player_entity, &entity_ref)
                    } else {
                        None
                    };
                    let resolved_cid = resolved_id
                        .and_then(|id| game.entities.get(&id).and_then(|e| e.card_id.clone()))
                        .or(entity_ref.card_id);
                    (resolved_id, resolved_cid)
                } else {
                    (entity_ref.entity_id, entity_ref.card_id)
                };
                self.blocks.push((block_type, eid, cid));
            }
            PowerEvent::BlockEnd => {
                self.block_depth = self.block_depth.saturating_sub(1);
                self.blocks.pop();
            }
            PowerEvent::ShuffleDeck { player_id } => {
                if let Some(game) = self.games.last_mut() {
                    game.events.push(ConstructedEvent::DeckShuffle { player_id });
                }
            }
            PowerEvent::MulliganChoice {
                player_name,
                player_id,
                entity_ids,
            } => {
                if let Some(game) = self.games.last_mut() {
                    let pid = player_id.or_else(|| {
                        game.player_names
                            .iter()
                            .find(|(_, n)| n.as_str() == player_name.as_str())
                            .map(|(&id, _)| id)
                    });
                    if let Some(pid) = pid {
                        game.mulligan_choice_entities.insert(pid, entity_ids);
                    }
                }
            }
            PowerEvent::MulliganSubmitted => {
                if let Some(game) = self.games.last_mut() {
                    game.local_mulligan_submitted = true;
                }
            }
        }
    }

    fn maybe_resume_reconnect(&mut self, seed: Option<&str>) {
        let Some(seed) = seed.filter(|s| !s.is_empty()) else {
            return;
        };
        if let Some(cur) = self.games.last_mut() {
            if cur.game_seed.is_none() {
                cur.game_seed = Some(seed.to_string());
            }
        }
        if self.games.len() < 2 {
            return;
        }
        let prev_matches = {
            let prev = &self.games[self.games.len() - 2];
            prev.game_seed.as_deref() == Some(seed) && !prev.complete
        };
        if prev_matches {
            self.games.pop();
            if let Some(prev) = self.games.last() {
                self.player_entity = prev.player_entity.clone();
            }
        }
    }

    fn apply_entity_def(&mut self, ed: EntityDef) {
        if self.games.is_empty() {
            return;
        }
        if ed.kind == EntityDefKind::Game {
            let seed = ed.tags.get("GAME_SEED").cloned();
            self.maybe_resume_reconnect(seed.as_deref());
        }

        let game = self.games.last_mut().expect("checked non-empty");

        if ed.kind == EntityDefKind::Player {
            if let (Some(pid), Some(eid)) = (ed.player_id, ed.entity_id) {
                self.player_entity.insert(pid, eid);
                game.player_entity.insert(pid, eid);
                if let Some(acc) = ed.account_lo {
                    game.player_accounts.insert(pid, acc);
                }
            }
        }

        let Some(eid) = ed.entity_id else {
            return;
        };

        let old_zone = game.entities.get(&eid).and_then(|e| e.zone().map(String::from));
        {
            let ent = game.entities.entry(eid).or_insert_with(|| ConstructedEntity {
                entity_id: eid,
                ..Default::default()
            });
            if let Some(ref cid) = ed.card_id {
                ent.card_id = Some(cid.clone());
            }
            for (k, v) in &ed.tags {
                ent.tags.insert(k.clone(), v.clone());
            }
            Self::note_deck_reveal(ent);
        }

        let new_zone = ed.tags.get("ZONE").cloned();
        if ed.kind == EntityDefKind::Full {
            if let Some(ref nz) = new_zone {
                let turns = game.turns;
                let mulligan_done = game.mulligan_done;
                if let Some(ent) = game.entities.get_mut(&eid) {
                    Self::stamp_hand(turns, mulligan_done, ent, old_zone.as_deref(), nz);
                }
            }
            if new_zone.as_deref() == Some(ZONE_DECK) {
                if !game.mulligan_done && self.block_depth == 0 {
                    game.initial_deck_ids.insert(eid);
                } else {
                    let during_mulligan = !game.mulligan_done;
                    Self::record_deck_entry(game, &self.blocks, eid, true, during_mulligan);
                }
            }
        } else if matches!(ed.kind, EntityDefKind::Show | EntityDefKind::Change) {
            if let Some(ref nz) = new_zone {
                if old_zone.as_deref() != Some(nz.as_str()) {
                    Self::zone_transition(game, &self.blocks, eid, old_zone.as_deref(), nz);
                }
            }
        }
    }

    fn apply_tag_change(&mut self, entity_ref: &EntityRef, tag: &str, value: &str, ts: &str) {
        let Some(game) = self.games.last_mut() else {
            return;
        };
        if !ts.is_empty() {
            game.last_ts = Some(ts.to_string());
        }

        let resolved_id = Self::resolve_id(game, &self.player_entity, entity_ref);

        if tag == "PLAYSTATE" && matches!(value, "WON" | "LOST" | "TIED") {
            if let Some(ref name) = entity_ref.name {
                game.results.insert(name.clone(), value.to_string());
                return;
            }
        }
        if tag == "PLAYSTATE" && value == "CONCEDED" {
            if let Some(ref name) = entity_ref.name {
                if game.conceded_by.is_empty() {
                    game.conceded_by = name.clone();
                    game.conceded_turn = game.turns;
                }
                return;
            }
        }
        if tag == "STATE" && value == "COMPLETE" {
            game.complete = true;
            return;
        }
        if tag == "TURN" {
            if let Ok(t) = value.parse::<i32>() {
                if t > game.turns {
                    game.close_turn((!ts.is_empty()).then_some(ts));
                }
                game.turns = game.turns.max(t);
            }
        }
        if tag == "MULLIGAN_STATE" {
            let pid = resolved_id
                .and_then(|eid| {
                    game.player_entity
                        .iter()
                        .find(|&(_, &peid)| peid == eid)
                        .map(|(&p, _)| p)
                })
                .or_else(|| {
                    entity_ref.name.as_deref().and_then(|name| {
                        game.player_names
                            .iter()
                            .find(|(_, n)| n.as_str() == name)
                            .map(|(&p, _)| p)
                    })
                });
            if let Some(pid) = pid {
                game.mulligan_state_by_player
                    .insert(pid, value.to_string());
            }
            if value == "DONE" {
                game.mulligan_done = true;
            }
        }

        let Some(eid) = resolved_id else {
            return;
        };

        if tag == "DAMAGE" {
            let is_sphere = game
                .entities
                .get(&eid)
                .and_then(|e| e.card_id.as_deref())
                == Some(SPHERE_CARD_ID);
            if is_sphere {
                Self::note_sphere(game, &self.blocks, eid, value);
            }
        }

        if tag == "ZONE" {
            let old_zone = game
                .entities
                .get(&eid)
                .and_then(|e| e.zone().map(String::from));
            if let Some(ent) = game.entities.get_mut(&eid) {
                ent.tags.insert("ZONE".to_string(), value.to_string());
                Self::note_deck_reveal(ent);
            }
            if old_zone.as_deref() != Some(value) {
                Self::zone_transition(game, &self.blocks, eid, old_zone.as_deref(), value);
            }
        } else {
            if let Some(ent) = game.entities.get_mut(&eid) {
                ent.tags.insert(tag.to_string(), value.to_string());
            }
            if tag == "CURRENT_PLAYER" && value == "1" {
                for (&pid, &peid) in &game.player_entity {
                    if peid == eid {
                        game.current_player = Some(pid);
                        break;
                    }
                }
            }
        }
    }

    fn stamp_hand(
        turns: i32,
        mulligan_done: bool,
        ent: &mut ConstructedEntity,
        old: Option<&str>,
        new: &str,
    ) {
        if new == ZONE_HAND && old != Some(ZONE_HAND) {
            ent.hand_turn = Some(turns);
            ent.hand_from_mulligan = !mulligan_done;
        } else if new != ZONE_HAND && old == Some(ZONE_HAND) {
            ent.hand_turn = None;
            ent.hand_from_mulligan = false;
        }
    }

    fn note_deck_reveal(ent: &mut ConstructedEntity) {
        if ent.card_id.is_some() && ent.zone() == Some(ZONE_DECK) {
            ent.revealed_in_deck = true;
        }
    }

    fn zone_transition(
        game: &mut ConstructedGame,
        blocks: &[(String, Option<i32>, Option<String>)],
        eid: i32,
        old: Option<&str>,
        new: &str,
    ) {
        let turns = game.turns;
        let mulligan_done = game.mulligan_done;
        let (controller, card_id, card_type) = {
            let Some(ent) = game.entities.get_mut(&eid) else {
                return;
            };
            Self::stamp_hand(turns, mulligan_done, ent, old, new);
            (
                ent.controller(),
                ent.card_id.clone(),
                ent.tags.get("CARDTYPE").cloned(),
            )
        };

        if old == Some(ZONE_DECK) && new == ZONE_HAND {
            game.events.push(ConstructedEvent::Draw {
                player_id: controller,
                entity_id: eid,
                card_id,
                during_mulligan: !mulligan_done,
                turn: turns,
            });
        } else if old == Some(ZONE_DECK) && new != ZONE_HAND {
            game.events.push(ConstructedEvent::DeckLeave {
                player_id: controller,
                entity_id: eid,
                card_id,
                to_zone: new.to_string(),
            });
        } else if old == Some(ZONE_PLAY)
            && new == ZONE_GRAVEYARD
            && card_type.as_deref() == Some("MINION")
        {
            game.events.push(ConstructedEvent::Death {
                player_id: controller,
                entity_id: eid,
                card_id,
                turn: turns,
            });
        } else if old == Some(ZONE_HAND)
            && matches!(new, ZONE_PLAY | ZONE_SECRET | ZONE_GRAVEYARD)
        {
            game.events.push(ConstructedEvent::Play {
                player_id: controller,
                entity_id: eid,
                card_id,
                turn: turns,
            });
        } else if new == ZONE_DECK {
            let created = !game.initial_deck_ids.contains(&eid);
            Self::record_deck_entry(game, blocks, eid, created, !mulligan_done);
        }
    }

    fn note_sphere(
        game: &mut ConstructedGame,
        blocks: &[(String, Option<i32>, Option<String>)],
        sphere_id: i32,
        value: &str,
    ) {
        let Some((btype, beid, _)) = blocks.last() else {
            return;
        };
        if btype != "TRIGGER" || *beid != Some(sphere_id) {
            return;
        }
        let Ok(new_dmg) = value.parse::<i32>() else {
            return;
        };
        let Some(sphere) = game.entities.get(&sphere_id) else {
            return;
        };
        if new_dmg <= sphere.int_tag("DAMAGE") {
            return;
        }
        let sphere_controller = sphere.controller();
        let sphere_id_str = sphere_id.to_string();

        let latest_copy = game
            .entities
            .values()
            .filter(|e| {
                e.tags.get("CREATOR").map(String::as_str) == Some(sphere_id_str.as_str())
                    && e.tags
                        .get("COPIED_FROM_ENTITY_ID")
                        .is_some_and(|v| !v.is_empty() && v != "0")
            })
            .max_by_key(|e| e.entity_id);

        if let Some(copy) = latest_copy {
            if let Some(orig) = copy
                .tags
                .get("COPIED_FROM_ENTITY_ID")
                .and_then(|v| v.parse::<i32>().ok())
            {
                let copy_cid = copy.card_id.clone();
                game.events.push(ConstructedEvent::DeckBottom {
                    player_id: sphere_controller,
                    entity_id: orig,
                    card_id: copy_cid,
                    source_card_id: SPHERE_CARD_ID.to_string(),
                });
            }
        }
    }

    fn record_deck_entry(
        game: &mut ConstructedGame,
        blocks: &[(String, Option<i32>, Option<String>)],
        eid: i32,
        created: bool,
        during_mulligan: bool,
    ) {
        let Some(ent) = game.entities.get(&eid) else {
            return;
        };
        let player_id = ent.controller();
        let card_id = ent.card_id.clone();
        let creator_card_id = ent
            .creator_entity_id()
            .and_then(|cid| game.entities.get(&cid).and_then(|c| c.card_id.clone()));
        let source_card_id = blocks
            .iter()
            .rev()
            .find_map(|(_, _, c)| c.clone());

        game.events.push(ConstructedEvent::DeckEntry {
            player_id,
            entity_id: eid,
            card_id,
            creator_card_id,
            created,
            during_mulligan,
            source_card_id,
        });
    }

    fn resolve_id(
        game: &mut ConstructedGame,
        player_entity: &HashMap<i32, i32>,
        entity_ref: &EntityRef,
    ) -> Option<i32> {
        if let Some(eid) = entity_ref.entity_id {
            let ent = game
                .entities
                .entry(eid)
                .or_insert_with(|| ConstructedEntity {
                    entity_id: eid,
                    ..Default::default()
                });
            if let Some(ref cid) = entity_ref.card_id {
                if ent.card_id.is_none() {
                    ent.card_id = Some(cid.clone());
                }
            }
            if let Some(ref name) = entity_ref.name {
                if ent.name.is_none() {
                    ent.name = Some(name.clone());
                }
            }
            return Some(eid);
        }
        if entity_ref.is_game {
            return None;
        }
        let name = entity_ref.name.as_deref()?;
        for (&pid, pname) in &game.player_names {
            if pname == name {
                if let Some(&peid) = player_entity.get(&pid) {
                    return Some(peid);
                }
            }
        }
        // Recover real BattleTag when Hearthstone initially logged "UNKNOWN HUMAN PLAYER"
        if name.contains('#') {
            let unbound: Vec<i32> = player_entity
                .keys()
                .copied()
                .filter(|pid| {
                    matches!(
                        game.player_names.get(pid).map(String::as_str),
                        None | Some("UNKNOWN HUMAN PLAYER")
                    )
                })
                .collect();
            if unbound.len() == 1 {
                let pid = unbound[0];
                game.player_names.insert(pid, name.to_string());
                return player_entity.get(&pid).copied();
            }
        }
        None
    }
}

/// Replay a complete `Power.log` file and return all reconstructed games.
pub fn replay_file(path: &Path) -> std::io::Result<Vec<ConstructedGame>> {
    let events = parse_file(path)?;
    let mut engine = ConstructedEngine::new();
    engine.feed(events);
    Ok(engine.games)
}

/// Deduce the local user's `GameAccountId.lo` from a series of games (strict majority, >= `minimum`).
#[must_use]
pub fn learn_own_account(games: &[ConstructedGame], minimum: usize) -> Option<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut total = 0usize;
    for g in games {
        let accs = g.accounts();
        if accs.is_empty() {
            continue;
        }
        total += 1;
        for a in accs {
            *counts.entry(a).or_insert(0) += 1;
        }
    }
    if total < minimum || counts.is_empty() {
        return None;
    }
    let mut ranked: Vec<(&str, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    if ranked.len() > 1 && ranked[0].1 == ranked[1].1 {
        return None;
    }
    Some(ranked[0].0.to_string())
}
