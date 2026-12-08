//! Godfrey's Atlas (`JAIL_509` / `JAIL_509e`): FIFO queue of overdrawn cards
//! returning to hand at -1 mana cost.
//!
//! Ported from Cairn's `atlas.py` (MIT).

use std::collections::{HashMap, HashSet};

use crate::constructed::state::{ConstructedGame, ZONE_SETASIDE};
use crate::data::cards::CardDatabase;

pub const GODFREY_CARD_ID: &str = "JAIL_509";
pub const ATLAS_ENCHANTMENT_ID: &str = "JAIL_509e";
pub const ATLAS_DISCOUNT: i32 = 1;

/// A card waiting in Godfrey's Atlas queue (FIFO order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtlasCard {
    pub label: String,
    /// Discounted mana cost when it enters hand.
    pub cost: i32,
    pub card_id: String,
    pub rarity: String,
    pub known: bool,
}

fn atlas_entity_ids(game: &ConstructedGame, player_id: Option<i32>) -> HashSet<i32> {
    let Some(pid) = player_id else {
        return HashSet::new();
    };
    game.entities
        .values()
        .filter(|e| {
            e.card_id.as_deref() == Some(ATLAS_ENCHANTMENT_ID) && e.controller() == Some(pid)
        })
        .map(|e| e.entity_id)
        .collect()
}

/// Ordered FIFO queue of cards currently waiting in `SETASIDE` via Godfrey's Atlas.
#[must_use]
pub fn queue(game: &ConstructedGame, db: &CardDatabase, player_id: Option<i32>) -> Vec<AtlasCard> {
    let atlas_ids = atlas_entity_ids(game, player_id);
    if atlas_ids.is_empty() {
        return Vec::new();
    }

    let mut queued: Vec<(i32, AtlasCard)> = Vec::new();
    for ent in game.entities.values() {
        let Some(creator) = ent.creator_entity_id() else {
            continue;
        };
        if !atlas_ids.contains(&creator) {
            continue;
        }
        let Some(real_id) = ent
            .tags
            .get("COPIED_FROM_ENTITY_ID")
            .and_then(|v| v.parse::<i32>().ok())
        else {
            continue;
        };
        let Some(real) = game.entities.get(&real_id) else {
            continue;
        };
        if real.zone() != Some(ZONE_SETASIDE) {
            continue;
        }
        let card = ent
            .card_id
            .as_deref()
            .and_then(|cid| db.get_by_card_id(cid));
        let base_cost = ent
            .tags
            .get("COST")
            .and_then(|v| v.parse::<i32>().ok())
            .or_else(|| card.and_then(|c| c.cost))
            .unwrap_or(0);
        queued.push((
            real_id,
            AtlasCard {
                label: card.map(|c| c.name.clone()).unwrap_or_default(),
                cost: (base_cost - ATLAS_DISCOUNT).max(0),
                card_id: ent.card_id.clone().unwrap_or_default(),
                rarity: card.map(|c| c.rarity.clone()).unwrap_or_default(),
                known: card.is_some(),
            },
        ));
    }

    queued.sort_by_key(|(id, _)| *id);
    queued.into_iter().map(|(_, c)| c).collect()
}

/// Map of `real_entity_id -> card_id` for every card revealed by Godfrey's Atlas
/// (persists even after the card leaves `SETASIDE` and enters the opponent's hand).
#[must_use]
pub fn revealed(game: &ConstructedGame, player_id: Option<i32>) -> HashMap<i32, String> {
    let atlas_ids = atlas_entity_ids(game, player_id);
    if atlas_ids.is_empty() {
        return HashMap::new();
    }
    let mut out = HashMap::new();
    for ent in game.entities.values() {
        let Some(creator) = ent.creator_entity_id() else {
            continue;
        };
        if !atlas_ids.contains(&creator) {
            continue;
        }
        let Some(ref cid) = ent.card_id else {
            continue;
        };
        let Some(real_id) = ent
            .tags
            .get("COPIED_FROM_ENTITY_ID")
            .and_then(|v| v.parse::<i32>().ok())
        else {
            continue;
        };
        out.insert(real_id, cid.clone());
    }
    out
}
