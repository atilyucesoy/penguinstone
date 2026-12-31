//! Pure Constructed UI view derived from `(ConstructedGame, Option<&PlayerDeck>, &CardDatabase)`.
//!
//! Ported from Cairn's `deck_view.py` (MIT). Recomputing the entire view from the
//! event log + live entity zones on each update avoids incremental drift bugs
//! (e.g., when cards arrive before the local player is identified or `SHOW_ENTITY`
//! reveals an entity several turns after it entered the deck).

use std::collections::{HashMap, HashSet};

use crate::constructed::decks_log::{PlayerDeck, QueueEvent};
use crate::constructed::deckstring::decode_deckstring;
use crate::constructed::edge_cases::atlas::{self, AtlasCard};
use crate::constructed::effects::{GlobalEffect, global_effects};
use crate::constructed::state::{
    ConstructedEntity, ConstructedEvent, ConstructedGame, ZONE_DECK, ZONE_HAND, round_number,
};
use crate::data::cards::CardDatabase;

pub const TOLVIR_CARD_ID: &str = "CATA_560";
pub const TOLVIR_COST: i32 = 1;
pub const FINLEY_CARD_ID: &str = "TSC_908";

/// A row in the player's decklist panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckCardRow {
    pub dbf_id: i32,
    pub name: String,
    /// Mana cost (`-1` when the card identity is hidden).
    pub cost: i32,
    pub total: u32,
    pub remaining: u32,
    pub card_id: String,
    pub rarity: String,
    /// True if this card entered the deck mid-game (gift, bomb, plague, copy).
    pub gift: bool,
    /// Name of the creating card (e.g. `"Soulbreaker Azalina"`), if known.
    pub origin: String,
}

/// Cards currently in the deck that arrived mid-game (or were moved to top/bottom).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryRow {
    pub label: String,
    pub origin: String,
    pub known: bool,
    pub count: u32,
    pub card_id: String,
    pub rarity: String,
    /// `""`, `"bottom"`, or `"top"`.
    pub pos: String,
}

/// A played card grouped by `(name, origin)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayedCardRow {
    pub label: String,
    pub count: u32,
    pub cost: i32,
    pub card_id: String,
    pub rarity: String,
    pub origin: String,
    pub created: bool,
}

/// A single slot in the opponent's hand (known or hidden).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OppHandSlot {
    pub label: String,
    pub known: bool,
    pub origin: String,
    pub creator_card_id: String,
    pub cost: i32,
    pub card_id: String,
    pub rarity: String,
    /// Round/mana turn when the card entered opponent's hand.
    pub turn: Option<i32>,
    pub from_mulligan: bool,
    pub is_coin: bool,
    pub pos: i32,
}

/// Card tracked in a specific zone (hand, opponent revealed deck, Tol'vir replay list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneCard {
    pub label: String,
    pub origin: String,
    pub count: u32,
    pub cost: i32,
    pub card_id: String,
    pub rarity: String,
    pub struck: bool,
}

/// Dead minion entry for graveyard / resurrection tracking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadMinion {
    pub label: String,
    pub count: u32,
    pub cost: i32,
    pub card_id: String,
    pub rarity: String,
}

/// Complete derived Constructed overlay view.
#[derive(Debug, Clone, Default)]
pub struct ConstructedView {
    pub deck_name: String,
    pub player_class: String,
    pub opponent_name: String,
    pub opponent_class: String,
    pub rows: Vec<DeckCardRow>,
    pub entries: Vec<EntryRow>,
    pub deck_bottom: Vec<EntryRow>,
    pub deck_top: Vec<EntryRow>,
    pub opponent_plays: Vec<PlayedCardRow>,
    pub my_plays: Vec<PlayedCardRow>,
    pub opponent_hand_slots: Vec<OppHandSlot>,
    pub my_hand: Vec<ZoneCard>,
    pub my_effects: Vec<GlobalEffect>,
    pub opp_effects: Vec<GlobalEffect>,
    pub my_replay: Vec<ZoneCard>,
    pub opp_replay: Vec<ZoneCard>,
    pub opp_deck_known: Vec<ZoneCard>,
    pub my_graveyard: Vec<DeadMinion>,
    pub opp_graveyard: Vec<DeadMinion>,
    pub my_atlas: Vec<AtlasCard>,
    pub opp_atlas: Vec<AtlasCard>,
    /// True count of cards in the local player's `DECK` zone.
    pub remaining_total: u32,
    /// True count of cards in the opponent's `DECK` zone.
    pub opp_remaining_total: u32,
    /// Local player hand count.
    pub my_hand_count: u32,
    /// Result for the local player (`""`, `"WON"`, `"LOST"`, `"TIED"`).
    pub result: String,
}

impl ConstructedView {
    /// Probability (0.0..=100.0) of drawing at least 1 copy of a card with `copies`
    /// remaining in the deck on the next single draw.
    #[must_use]
    pub fn draw_chance_pct(&self, copies: u32) -> f64 {
        if self.remaining_total == 0 || copies == 0 {
            return 0.0;
        }
        ((copies.min(self.remaining_total) as f64) / (self.remaining_total as f64)) * 100.0
    }
}

/// Resolve hero class (`"PRIEST"`, `"WARLOCK"`, ...) for a player ID.
#[must_use]
pub fn player_class(game: &ConstructedGame, db: &CardDatabase, player_id: Option<i32>) -> Option<String> {
    let pid = player_id?;
    let hero_id = game.hero_card_id(pid)?;
    let card = db.get_by_card_id(hero_id)?;
    (!card.card_class.is_empty()).then(|| card.card_class.clone())
}

/// Resolve opponent's hero class.
#[must_use]
pub fn opponent_class(
    game: &ConstructedGame,
    db: &CardDatabase,
    own_account: Option<&str>,
) -> Option<String> {
    let local = game.local_player_id(own_account)?;
    let opp = game.opponent_player_id(local)?;
    player_class(game, db, Some(opp))
}

/// Pick the queued deck from `Decks.log` (`Finding Game With Deck:` immediately before `CREATE_GAME`).
#[must_use]
pub fn pick_queued_deck<'a>(
    queue_events: &'a [QueueEvent],
    game: &ConstructedGame,
) -> Option<&'a PlayerDeck> {
    if game.game_type.as_deref() == Some("GT_VS_FRIEND") {
        // Friendly challenges do not emit Finding Game With Deck
        return None;
    }
    if queue_events.is_empty() {
        return None;
    }
    let Some(ref game_ts) = game.ts else {
        return queue_events.last().map(|q| &q.deck);
    };
    let before = queue_events
        .iter()
        .filter(|q| q.ts.as_str() <= game_ts.as_str())
        .next_back();
    Some(&before.unwrap_or_else(|| queue_events.last().expect("non-empty")).deck)
}

/// Deduce the played deck from the player's `Decks.log` library when no queue event
/// exists (e.g. Friendly Challenge or mid-game launch). Only returns a match when
/// uniquely disambiguated.
#[must_use]
pub fn identify_deck_from_library<'a>(
    game: &ConstructedGame,
    decks: &'a [PlayerDeck],
    db: &CardDatabase,
    own_account: Option<&str>,
) -> Option<&'a PlayerDeck> {
    let local = game.local_player_id(own_account)?;
    if decks.is_empty() {
        return None;
    }
    let klass = player_class(game, db, Some(local));
    let mut candidates: Vec<(&PlayerDeck, HashSet<i32>)> = Vec::new();

    for deck in decks {
        if deck.deckstring.is_empty() {
            continue;
        }
        let Ok(decoded) = decode_deckstring(&deck.deckstring) else {
            continue;
        };
        if let Some(ref k) = klass {
            if let Some(hero_dbf) = decoded.heroes.first() {
                if let Some(hero_card) = db.get_by_dbf_id(*hero_dbf) {
                    if !hero_card.card_class.is_empty() && hero_card.card_class != *k {
                        continue;
                    }
                }
            }
        }
        let card_set: HashSet<i32> = decoded.cards.into_iter().map(|(dbf, _)| dbf).collect();
        candidates.push((deck, card_set));
    }

    if candidates.is_empty() {
        return None;
    }

    for ev in &game.events {
        if candidates.len() == 1 {
            break;
        }
        let ConstructedEvent::Draw {
            player_id: Some(pid),
            card_id: Some(cid),
            ..
        } = ev
        else {
            continue;
        };
        if *pid != local {
            continue;
        }
        let Some(dbf) = db.card_id_to_dbf_id(cid) else {
            continue;
        };
        let remaining: Vec<_> = candidates
            .iter()
            .filter(|(_, set)| set.contains(&dbf))
            .cloned()
            .collect();
        if !remaining.is_empty() {
            candidates = remaining;
        }
    }

    (candidates.len() == 1).then(|| candidates[0].0)
}

/// Cards of a given **printed** mana cost played by `player_id` since `since_turn`,
/// optionally filtered by card types (`&["MINION"]`).
#[must_use]
pub fn plays_costing(
    game: &ConstructedGame,
    db: &CardDatabase,
    player_id: Option<i32>,
    cost: i32,
    since_turn: i32,
    allowed_types: Option<&[&str]>,
) -> Vec<ZoneCard> {
    let Some(pid) = player_id else {
        return Vec::new();
    };
    let mut grouped: HashMap<String, ZoneCard> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for ev in &game.events {
        let ConstructedEvent::Play {
            player_id: Some(p),
            card_id: Some(cid),
            turn,
            ..
        } = ev
        else {
            continue;
        };
        if *p != pid || *turn < since_turn {
            continue;
        }
        let Some(card) = db.get_by_card_id(cid) else {
            continue;
        };
        if card.cost.unwrap_or(0) != cost {
            continue;
        }
        if let Some(types) = allowed_types {
            if !types.iter().any(|&t| t == card.card_type) {
                continue;
            }
        }
        if let Some(row) = grouped.get_mut(cid) {
            row.count += 1;
        } else {
            order.push(cid.clone());
            grouped.insert(
                cid.clone(),
                ZoneCard {
                    label: card.name.clone(),
                    origin: String::new(),
                    count: 1,
                    cost,
                    card_id: cid.clone(),
                    rarity: card.rarity.clone(),
                    struck: false,
                },
            );
        }
    }

    order
        .into_iter()
        .filter_map(|k| grouped.remove(&k))
        .collect()
}

fn puts_at_bottom(db: &CardDatabase, card_id: Option<&str>) -> bool {
    let Some(cid) = card_id.filter(|s| !s.is_empty()) else {
        return false;
    };
    cid == FINLEY_CARD_ID || db.get_by_card_id(cid).is_some_and(|c| c.puts_at_bottom())
}

fn puts_at_top(db: &CardDatabase, card_id: Option<&str>) -> bool {
    let Some(cid) = card_id.filter(|s| !s.is_empty()) else {
        return false;
    };
    db.get_by_card_id(cid).is_some_and(|c| c.puts_at_top())
}

fn creator_card_id(game: &ConstructedGame, entity_id: i32) -> String {
    game.entities
        .get(&entity_id)
        .and_then(|e| e.creator_entity_id())
        .and_then(|cid| game.entities.get(&cid))
        .and_then(|c| c.card_id.clone())
        .unwrap_or_default()
}

fn live_card_id<'a>(
    game: &'a ConstructedGame,
    entity_id: i32,
    fallback: Option<&'a str>,
) -> &'a str {
    game.entities
        .get(&entity_id)
        .and_then(|e| e.card_id.as_deref())
        .or(fallback)
        .unwrap_or("")
}

fn bottom_row(db: &CardDatabase, card_id: Option<&str>, source_id: Option<&str>) -> EntryRow {
    let card = card_id.and_then(|cid| db.get_by_card_id(cid));
    let source = source_id.and_then(|sid| db.get_by_card_id(sid));
    EntryRow {
        label: card.map(|c| c.name.clone()).unwrap_or_else(|| "?".into()),
        origin: source.map(|c| c.name.clone()).unwrap_or_default(),
        known: card.is_some(),
        count: 1,
        card_id: card_id.unwrap_or("").to_string(),
        rarity: card.map(|c| c.rarity.clone()).unwrap_or_default(),
        pos: "bottom".to_string(),
    }
}

fn tolvir_relevant(
    game: &ConstructedGame,
    db: &CardDatabase,
    player_id: Option<i32>,
    rows: &[DeckCardRow],
) -> bool {
    let Some(pid) = player_id else {
        return false;
    };
    if player_class(game, db, Some(pid)).as_deref() == Some("HUNTER") {
        return true;
    }
    if rows.iter().any(|r| r.card_id == TOLVIR_CARD_ID) {
        return true;
    }
    game.entities
        .values()
        .any(|e| e.card_id.as_deref() == Some(TOLVIR_CARD_ID) && e.controller() == Some(pid))
}

fn opponent_coin_entity(game: &ConstructedGame, opp_id: Option<i32>) -> Option<i32> {
    let opp = opp_id?;
    let first_player = game.player_entity.iter().find_map(|(&pid, &eid)| {
        game.entities
            .get(&eid)
            .filter(|e| e.tags.get("FIRST_PLAYER").map(String::as_str) == Some("1"))
            .map(|_| pid)
    })?;
    if first_player == opp {
        return None;
    }
    // If opponent already played a coin card, don't label another card as The Coin
    if game
        .entities
        .values()
        .any(|e| e.controller() == Some(opp) && e.tags.get("COIN_CARD").map(String::as_str) == Some("1"))
    {
        return None;
    }
    game.entities
        .values()
        .filter(|e| e.controller() == Some(opp) && e.zone() == Some(ZONE_HAND) && e.hand_from_mulligan)
        .max_by_key(|e| e.entity_id)
        .map(|e| e.entity_id)
}

fn build_opponent_hand_slots(
    game: &ConstructedGame,
    db: &CardDatabase,
    local: i32,
) -> Vec<OppHandSlot> {
    let opp_id = game.opponent_player_id(local);
    let coin_eid = opponent_coin_entity(game, opp_id);
    let by_atlas = atlas::revealed(game, opp_id);
    let mut slots = Vec::new();

    for ent in game.entities.values() {
        if ent.zone() != Some(ZONE_HAND) || ent.controller().is_none_or(|p| p == local) {
            continue;
        }
        let cid = ent
            .card_id
            .as_deref()
            .or_else(|| by_atlas.get(&ent.entity_id).map(String::as_str))
            .unwrap_or("");
        let card = (!cid.is_empty()).then(|| db.get_by_card_id(cid)).flatten();
        let creator_id = creator_card_id(game, ent.entity_id);
        let creator = (!creator_id.is_empty())
            .then(|| db.get_by_card_id(&creator_id))
            .flatten();

        let is_coin = card.is_none() && coin_eid == Some(ent.entity_id);
        let (label, known, cost, rarity) = if let Some(c) = card {
            (c.name.clone(), true, c.cost.unwrap_or(0), c.rarity.clone())
        } else if is_coin {
            (crate::i18n::tr("The Coin").to_string(), true, 0, String::new())
        } else {
            ("?".to_string(), false, -1, String::new())
        };

        slots.push(OppHandSlot {
            label,
            known,
            origin: creator.map(|c| c.name.clone()).unwrap_or_default(),
            creator_card_id: if creator.is_some() {
                creator_id
            } else {
                String::new()
            },
            cost,
            card_id: cid.to_string(),
            rarity,
            turn: ent.hand_turn.map(round_number),
            from_mulligan: ent.hand_from_mulligan,
            is_coin,
            pos: ent.int_tag("ZONE_POSITION"),
        });
    }

    slots.sort_by(|a, b| {
        let pa = if a.pos == 0 { 99 } else { a.pos };
        let pb = if b.pos == 0 { 99 } else { b.pos };
        pa.cmp(&pb)
            .then_with(|| a.turn.unwrap_or(-1).cmp(&b.turn.unwrap_or(-1)))
            .then_with(|| a.label.cmp(&b.label))
    });
    slots
}

fn build_revealed_deck(
    game: &ConstructedGame,
    db: &CardDatabase,
    player_id: Option<i32>,
) -> Vec<ZoneCard> {
    let Some(pid) = player_id else {
        return Vec::new();
    };
    let mut grouped: HashMap<(String, String, bool), ZoneCard> = HashMap::new();
    for ent in game.entities.values() {
        if !ent.revealed_in_deck || ent.controller() != Some(pid) {
            continue;
        }
        let Some(ref cid) = ent.card_id else {
            continue;
        };
        let Some(card) = db.get_by_card_id(cid) else {
            continue;
        };
        if card.card_type == "HERO_POWER" {
            continue;
        }
        let creator_id = creator_card_id(game, ent.entity_id);
        let origin = db
            .get_by_card_id(&creator_id)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let struck = ent.zone() != Some(ZONE_DECK);
        let key = (cid.clone(), origin.clone(), struck);
        if let Some(existing) = grouped.get_mut(&key) {
            existing.count += 1;
        } else {
            grouped.insert(
                key,
                ZoneCard {
                    label: card.name.clone(),
                    origin,
                    count: 1,
                    cost: card.cost.unwrap_or(0),
                    card_id: cid.clone(),
                    rarity: card.rarity.clone(),
                    struck,
                },
            );
        }
    }
    let mut out: Vec<ZoneCard> = grouped.into_values().collect();
    out.sort_by(|a, b| {
        a.struck
            .cmp(&b.struck)
            .then_with(|| a.cost.cmp(&b.cost))
            .then_with(|| a.label.cmp(&b.label))
    });
    out
}

fn build_zone_cards(
    game: &ConstructedGame,
    db: &CardDatabase,
    player_id: Option<i32>,
    zone: &str,
) -> Vec<ZoneCard> {
    let Some(pid) = player_id else {
        return Vec::new();
    };
    let mut grouped: HashMap<(String, String), ZoneCard> = HashMap::new();
    for ent in game.entities.values() {
        if ent.zone() != Some(zone) || ent.controller() != Some(pid) {
            continue;
        }
        let Some(ref cid) = ent.card_id else {
            continue;
        };
        let Some(card) = db.get_by_card_id(cid) else {
            continue;
        };
        if card.card_type == "HERO_POWER" {
            continue;
        }
        let creator_id = creator_card_id(game, ent.entity_id);
        let origin = db
            .get_by_card_id(&creator_id)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let key = (cid.clone(), origin.clone());
        if let Some(existing) = grouped.get_mut(&key) {
            existing.count += 1;
        } else {
            grouped.insert(
                key,
                ZoneCard {
                    label: card.name.clone(),
                    origin,
                    count: 1,
                    cost: card.cost.unwrap_or(0),
                    card_id: cid.clone(),
                    rarity: card.rarity.clone(),
                    struck: false,
                },
            );
        }
    }
    let mut out: Vec<ZoneCard> = grouped.into_values().collect();
    out.sort_by(|a, b| a.cost.cmp(&b.cost).then_with(|| a.label.cmp(&b.label)));
    out
}

fn build_graveyard(
    game: &ConstructedGame,
    db: &CardDatabase,
    player_id: Option<i32>,
) -> Vec<DeadMinion> {
    let Some(pid) = player_id else {
        return Vec::new();
    };
    let mut grouped: HashMap<String, DeadMinion> = HashMap::new();
    for ev in &game.events {
        let ConstructedEvent::Death {
            player_id: Some(p),
            card_id: Some(cid),
            ..
        } = ev
        else {
            continue;
        };
        if *p != pid {
            continue;
        }
        let Some(card) = db.get_by_card_id(cid) else {
            continue;
        };
        if let Some(row) = grouped.get_mut(cid) {
            row.count += 1;
        } else {
            grouped.insert(
                cid.clone(),
                DeadMinion {
                    label: card.name.clone(),
                    count: 1,
                    cost: card.cost.unwrap_or(0),
                    card_id: cid.clone(),
                    rarity: card.rarity.clone(),
                },
            );
        }
    }
    let mut out: Vec<DeadMinion> = grouped.into_values().collect();
    out.sort_by(|a, b| b.cost.cmp(&a.cost).then_with(|| a.label.cmp(&b.label)));
    out
}

/// Compute the full [`ConstructedView`] from the current game, active decklist, and card database.
#[must_use]
pub fn compute_deck_view(
    game: &ConstructedGame,
    deck: Option<&PlayerDeck>,
    db: &CardDatabase,
    own_account: Option<&str>,
) -> ConstructedView {
    let mut view = ConstructedView::default();
    let local = game.local_player_id(own_account);

    if let Some(lpid) = local {
        let opp_id = game.opponent_player_id(lpid);
        view.player_class = player_class(game, db, Some(lpid)).unwrap_or_default();
        view.opponent_class = player_class(game, db, opp_id).unwrap_or_default();

        let local_name = game
            .player_names
            .get(&lpid)
            .map(String::as_str)
            .unwrap_or("");
        let mut opp_names: Vec<&str> = game
            .player_names
            .iter()
            .filter(|&(&p, _)| p != lpid)
            .map(|(_, n)| n.as_str())
            .collect();
        for name in game.results.keys() {
            if name != local_name {
                opp_names.insert(0, name.as_str());
            }
        }
        let opponent = opp_names
            .into_iter()
            .find(|&n| n != "UNKNOWN HUMAN PLAYER")
            .map(String::from)
            .unwrap_or_else(|| {
                opp_id
                    .and_then(|pid| game.hero_card_id(pid))
                    .and_then(|hid| db.get_by_card_id(hid))
                    .map(|c| c.name.clone())
                    .unwrap_or_else(|| "Opponent".to_string())
            });
        view.opponent_name = opponent;
        view.result = game.results.get(local_name).cloned().unwrap_or_default();
    }

    // Starting deck composition from deckstring
    let mut counts: HashMap<i32, u32> = HashMap::new();
    if let Some(deck) = deck {
        view.deck_name = deck.name.clone();
        if let Ok(decoded) = decode_deckstring(&deck.deckstring) {
            for (dbf_id, count) in decoded.cards {
                *counts.entry(dbf_id).or_insert(0) += count;
            }
        }
    }
    let mut remaining = counts.clone();

    // Ordered insertion tracking for live mid-game deck entries and bottom-of-deck rows
    let mut live_entries: HashMap<i32, EntryRow> = HashMap::new();
    let mut live_order: Vec<i32> = Vec::new();
    let mut known_bottom: HashMap<i32, EntryRow> = HashMap::new();
    let mut known_bottom_order: Vec<i32> = Vec::new();

    let mut opp_counts: HashMap<(String, String), PlayedCardRow> = HashMap::new();
    let mut my_counts: HashMap<(String, String), PlayedCardRow> = HashMap::new();

    for ev in &game.events {
        match ev {
            ConstructedEvent::DeckShuffle { player_id } => {
                if local.is_none() || Some(*player_id) == local {
                    known_bottom.clear();
                    known_bottom_order.clear();
                    for entry in live_entries.values_mut() {
                        entry.pos.clear();
                    }
                }
            }
            ConstructedEvent::DeckBottom {
                player_id,
                entity_id,
                card_id,
                source_card_id,
            } => {
                let mine = local.is_none() || *player_id == local;
                if mine {
                    if let Some(entry) = live_entries.get_mut(entity_id) {
                        entry.pos = "bottom".to_string();
                    } else {
                        if !known_bottom.contains_key(entity_id) {
                            known_bottom_order.push(*entity_id);
                        }
                        known_bottom.insert(
                            *entity_id,
                            bottom_row(db, card_id.as_deref(), Some(source_card_id.as_str())),
                        );
                    }
                }
            }
            ConstructedEvent::Draw {
                player_id,
                entity_id,
                card_id,
                ..
            }
            | ConstructedEvent::DeckLeave {
                player_id,
                entity_id,
                card_id,
                ..
            } => {
                let mine = local.is_none() || *player_id == local;
                if mine {
                    known_bottom.remove(entity_id);
                    if live_entries.remove(entity_id).is_some() {
                        continue;
                    }
                    if let Some(dbf) = card_id
                        .as_deref()
                        .and_then(|cid| db.card_id_to_dbf_id(cid))
                    {
                        if let Some(r) = remaining.get_mut(&dbf) {
                            if *r > 0 {
                                *r -= 1;
                            }
                        }
                    }
                }
            }
            ConstructedEvent::DeckEntry {
                player_id,
                entity_id,
                card_id,
                creator_card_id: ev_creator_cid,
                created,
                during_mulligan,
                source_card_id,
            } => {
                let mine = local.is_none() || *player_id == local;
                if !mine {
                    continue;
                }
                if !created {
                    if let Some(dbf) = card_id
                        .as_deref()
                        .and_then(|cid| db.card_id_to_dbf_id(cid))
                    {
                        if let Some(&total_in_list) = counts.get(&dbf) {
                            let rem = remaining.entry(dbf).or_insert(0);
                            *rem = (*rem + 1).min(total_in_list);
                            if puts_at_bottom(db, source_card_id.as_deref()) {
                                if !known_bottom.contains_key(entity_id) {
                                    known_bottom_order.push(*entity_id);
                                }
                                let live_cid = live_card_id(game, *entity_id, card_id.as_deref());
                                known_bottom.insert(
                                    *entity_id,
                                    bottom_row(
                                        db,
                                        (!live_cid.is_empty()).then_some(live_cid),
                                        source_card_id.as_deref(),
                                    ),
                                );
                            }
                            continue;
                        }
                    }
                }
                if *created || !during_mulligan {
                    let cid = live_card_id(game, *entity_id, card_id.as_deref()).to_string();
                    let card = (!cid.is_empty())
                        .then(|| db.get_by_card_id(&cid))
                        .flatten();
                    let live_creator = creator_card_id(game, *entity_id);
                    let creator_id = if !live_creator.is_empty() {
                        live_creator
                    } else {
                        ev_creator_cid.clone().unwrap_or_default()
                    };
                    let mut creator = (!creator_id.is_empty())
                        .then(|| db.get_by_card_id(&creator_id))
                        .flatten();

                    let pos = if puts_at_bottom(db, Some(&creator_id))
                        || puts_at_bottom(db, source_card_id.as_deref())
                    {
                        "bottom".to_string()
                    } else if puts_at_top(db, Some(&creator_id)) {
                        "top".to_string()
                    } else {
                        String::new()
                    };

                    if creator.is_none() && !pos.is_empty() {
                        creator = source_card_id
                            .as_deref()
                            .and_then(|sid| db.get_by_card_id(sid));
                    }

                    if !live_entries.contains_key(entity_id) {
                        live_order.push(*entity_id);
                    }
                    live_entries.insert(
                        *entity_id,
                        EntryRow {
                            label: card.map(|c| c.name.clone()).unwrap_or_else(|| "?".into()),
                            origin: creator.map(|c| c.name.clone()).unwrap_or_default(),
                            known: card.is_some(),
                            count: 1,
                            card_id: cid,
                            rarity: card.map(|c| c.rarity.clone()).unwrap_or_default(),
                            pos,
                        },
                    );
                }
            }
            ConstructedEvent::Play {
                player_id,
                entity_id,
                card_id,
                ..
            } => {
                if let Some(lpid) = local {
                    let Some(cid) = card_id.as_deref() else {
                        continue;
                    };
                    let Some(card) = db.get_by_card_id(cid) else {
                        continue;
                    };
                    let mine = *player_id == Some(lpid);
                    let target = if mine { &mut my_counts } else { &mut opp_counts };
                    let cid_creator = creator_card_id(game, *entity_id);
                    let origin = db
                        .get_by_card_id(&cid_creator)
                        .map(|c| c.name.clone())
                        .unwrap_or_default();
                    let key = (card.name.clone(), origin.clone());
                    if let Some(row) = target.get_mut(&key) {
                        row.count += 1;
                    } else {
                        target.insert(
                            key,
                            PlayedCardRow {
                                label: card.name.clone(),
                                count: 1,
                                cost: card.cost.unwrap_or(0),
                                card_id: card.card_id.clone(),
                                rarity: card.rarity.clone(),
                                origin,
                                created: !cid_creator.is_empty(),
                            },
                        );
                    }
                }
            }
            ConstructedEvent::Death { .. } => {}
        }
    }

    // Assemble main deck rows
    for (&dbf_id, &total) in &counts {
        let card = db.get_by_dbf_id(dbf_id);
        view.rows.push(DeckCardRow {
            dbf_id,
            name: card
                .map(|c| c.name.clone())
                .unwrap_or_else(|| format!("dbfId:{dbf_id}")),
            cost: card.and_then(|c| c.cost).unwrap_or(0),
            total,
            remaining: *remaining.get(&dbf_id).unwrap_or(&0),
            card_id: card.map(|c| c.card_id.clone()).unwrap_or_default(),
            rarity: card.map(|c| c.rarity.clone()).unwrap_or_default(),
            gift: false,
            origin: String::new(),
        });
    }

    // Group mid-game entries preserving insertion order
    let mut grouped_entries: HashMap<(String, String, String), EntryRow> = HashMap::new();
    let mut grouped_order: Vec<(String, String, String)> = Vec::new();
    for eid in live_order {
        let Some(entry) = live_entries.remove(&eid) else {
            continue;
        };
        let key = (entry.label.clone(), entry.origin.clone(), entry.pos.clone());
        if let Some(existing) = grouped_entries.get_mut(&key) {
            existing.count += 1;
        } else {
            grouped_order.push(key.clone());
            grouped_entries.insert(key, entry);
        }
    }

    for key in grouped_order {
        if let Some(entry) = grouped_entries.remove(&key) {
            match entry.pos.as_str() {
                "bottom" => view.deck_bottom.push(entry),
                "top" => view.deck_top.push(entry),
                _ => view.entries.push(entry),
            }
        }
    }

    // Group known-list bottom entries
    let mut bottom_grouped: HashMap<(String, String), EntryRow> = HashMap::new();
    let mut bottom_order: Vec<(String, String)> = Vec::new();
    for eid in known_bottom_order {
        let Some(entry) = known_bottom.remove(&eid) else {
            continue;
        };
        let key = (entry.label.clone(), entry.origin.clone());
        if let Some(existing) = bottom_grouped.get_mut(&key) {
            existing.count += 1;
        } else {
            bottom_order.push(key.clone());
            bottom_grouped.insert(key, entry);
        }
    }
    for key in bottom_order {
        if let Some(entry) = bottom_grouped.remove(&key) {
            view.deck_bottom.push(entry);
        }
    }

    // Merge unpositioned mid-game entries into the main decklist with gift=true
    for entry in &view.entries {
        let card = entry
            .known
            .then(|| db.get_by_card_id(&entry.card_id))
            .flatten();
        view.rows.push(DeckCardRow {
            dbf_id: card.map(|c| c.dbf_id).unwrap_or(0),
            name: entry.label.clone(),
            cost: card.map(|c| c.cost.unwrap_or(0)).unwrap_or(-1),
            total: entry.count,
            remaining: entry.count,
            card_id: if entry.known {
                entry.card_id.clone()
            } else {
                String::new()
            },
            rarity: entry.rarity.clone(),
            gift: true,
            origin: entry.origin.clone(),
        });
    }

    view.rows.sort_by(|a, b| {
        let ca = if a.cost < 0 { 99 } else { a.cost };
        let cb = if b.cost < 0 { 99 } else { b.cost };
        ca.cmp(&cb).then_with(|| a.name.cmp(&b.name))
    });

    view.opponent_plays = opp_counts.into_values().collect();
    view.opponent_plays.sort_by(|a, b| {
        a.created
            .cmp(&b.created)
            .then_with(|| a.cost.cmp(&b.cost))
            .then_with(|| a.label.cmp(&b.label))
    });

    view.my_plays = my_counts.into_values().collect();
    view.my_plays.sort_by(|a, b| {
        a.created
            .cmp(&b.created)
            .then_with(|| a.cost.cmp(&b.cost))
            .then_with(|| a.label.cmp(&b.label))
    });

    if let Some(lpid) = local {
        let opp_id = game.opponent_player_id(lpid);
        view.opponent_hand_slots = build_opponent_hand_slots(game, db, lpid);
        view.my_hand = build_zone_cards(game, db, Some(lpid), ZONE_HAND);
        view.my_hand_count = game
            .entities
            .values()
            .filter(|e| e.zone() == Some(ZONE_HAND) && e.controller() == Some(lpid))
            .count() as u32;
        view.my_graveyard = build_graveyard(game, db, Some(lpid));
        view.opp_graveyard = build_graveyard(game, db, opp_id);
        view.my_effects = global_effects(game, db, Some(lpid));
        view.opp_effects = global_effects(game, db, opp_id);
        view.opp_deck_known = build_revealed_deck(game, db, opp_id);
        view.my_atlas = atlas::queue(game, db, Some(lpid));
        view.opp_atlas = atlas::queue(game, db, opp_id);

        if tolvir_relevant(game, db, Some(lpid), &view.rows) {
            view.my_replay = plays_costing(
                game,
                db,
                Some(lpid),
                TOLVIR_COST,
                0,
                Some(&["MINION"]),
            );
        }
        if tolvir_relevant(game, db, opp_id, &[]) {
            view.opp_replay =
                plays_costing(game, db, opp_id, TOLVIR_COST, 0, Some(&["MINION"]));
        }

        // Zone-truth deck totals (exact even when unknown cards enter deck, e.g. Azalina)
        view.remaining_total = game
            .entities
            .values()
            .filter(|e| e.zone() == Some(ZONE_DECK) && e.controller() == Some(lpid))
            .count() as u32;
        if let Some(opid) = opp_id {
            view.opp_remaining_total = game
                .entities
                .values()
                .filter(|e| e.zone() == Some(ZONE_DECK) && e.controller() == Some(opid))
                .count() as u32;
        }
    } else {
        view.remaining_total = remaining.values().sum::<u32>()
            + view.entries.iter().map(|e| e.count).sum::<u32>();
    }

    view
}

/// Helper to check whether an entity is a minion on board.
#[allow(dead_code)]
pub(crate) fn is_board_minion(e: &ConstructedEntity) -> bool {
    e.zone() == Some("PLAY") && e.tags.get("CARDTYPE").map(String::as_str) == Some("MINION")
}
