//! Resurrection and Discover pools shown on card hover.
//!
//! Ported from Cairn's `pools.py` (MIT).

use std::collections::HashMap;

use crate::constructed::state::{ConstructedEvent, ConstructedGame};
use crate::data::cards::{CardDatabase, CardInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolSource {
    Deaths,
    Played,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolEntry {
    pub name: String,
    pub cost: i32,
    pub count: u32,
    pub card_id: String,
}

struct PoolDef {
    card_id: &'static str,
    label: &'static str,
    source: PoolSource,
    predicate: fn(&CardInfo) -> bool,
}

const POOL_DEFS: &[PoolDef] = &[
    PoolDef {
        card_id: "EDR_891",
        label: "Dead Deathrattle (≤ 4 mana)",
        source: PoolSource::Deaths,
        predicate: |c| c.has_deathrattle() && c.cost.unwrap_or(0) <= 4,
    },
    PoolDef {
        card_id: "EDR_892",
        label: "Dead Deathrattle (≥ 5 mana)",
        source: PoolSource::Deaths,
        predicate: |c| c.has_deathrattle() && c.cost.unwrap_or(0) >= 5,
    },
    PoolDef {
        card_id: "MIS_102",
        label: "Played Deathrattle minions",
        source: PoolSource::Played,
        predicate: |c| c.has_deathrattle(),
    },
];

/// Compute `(pool_label, entries)` for a hovered `card_id` belonging to `player_id`.
#[must_use]
pub fn pool_for(
    game: &ConstructedGame,
    db: &CardDatabase,
    card_id: &str,
    player_id: Option<i32>,
) -> Option<(&'static str, Vec<PoolEntry>)> {
    let pid = player_id?;
    let def = POOL_DEFS.iter().find(|d| d.card_id == card_id)?;

    let mut counts: HashMap<&str, u32> = HashMap::new();
    for ev in &game.events {
        let cid = match (def.source, ev) {
            (
                PoolSource::Deaths,
                ConstructedEvent::Death {
                    player_id: Some(p),
                    card_id: Some(c),
                    ..
                },
            ) if *p == pid => c.as_str(),
            (
                PoolSource::Played,
                ConstructedEvent::Play {
                    player_id: Some(p),
                    card_id: Some(c),
                    ..
                },
            ) if *p == pid => c.as_str(),
            _ => continue,
        };
        let Some(card) = db.get_by_card_id(cid) else {
            continue;
        };
        if card.card_type != "MINION" {
            continue;
        }
        if (def.predicate)(card) {
            *counts.entry(cid).or_insert(0) += 1;
        }
    }

    let mut entries: Vec<PoolEntry> = counts
        .into_iter()
        .filter_map(|(cid, count)| {
            let card = db.get_by_card_id(cid)?;
            Some(PoolEntry {
                name: card.name.clone(),
                cost: card.cost.unwrap_or(0),
                count,
                card_id: cid.to_string(),
            })
        })
        .collect();
    entries.sort_by(|a, b| a.cost.cmp(&b.cost).then_with(|| a.name.cmp(&b.name)));
    Some((def.label, entries))
}
