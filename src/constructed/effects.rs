//! Structural Global Effects detector (zero per-expansion card list).
//!
//! Ported from Cairn's `effects.py` (MIT).
//! Finds active `ENCHANTMENT` entities in `PLAY` whose `ATTACHED` target is
//! `PLAYER`, `HERO`, or `GAME`, and resolves the originating card via `CREATOR`
//! or by stripping `e\d*`/`t\d*` enchantment suffixes.

use std::collections::HashMap;

use lazy_static::lazy_static;
use regex::Regex;

use crate::constructed::state::{ConstructedEntity, ConstructedGame, ZONE_PLAY};
use crate::data::cards::CardDatabase;

const GLOBAL_TARGETS: [&str; 3] = ["PLAYER", "HERO", "GAME"];

lazy_static! {
    static ref ENCHANTMENT_SUFFIX_RE: Regex =
        Regex::new(r"^(?P<base>.+?)(?:e\d*|t\d*)$").expect("valid suffix regex");
}

/// An active global/aura effect grouped by card ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalEffect {
    pub label: String,
    pub card_id: String,
    pub count: u32,
    pub rarity: String,
    /// Card that created this enchantment (shown on hover for full art & rules text).
    pub source_card_id: String,
    pub source_name: String,
}

fn source_of(game: &ConstructedGame, db: &CardDatabase, ent: &ConstructedEntity) -> String {
    if let Some(cid) = ent.creator_entity_id() {
        if let Some(creator) = game.entities.get(&cid) {
            if let Some(ref card_id) = creator.card_id {
                if db.get_by_card_id(card_id).is_some() {
                    return card_id.clone();
                }
            }
        }
    }
    if let Some(ref cid) = ent.card_id {
        if let Some(caps) = ENCHANTMENT_SUFFIX_RE.captures(cid) {
            let base = &caps["base"];
            if db.get_by_card_id(base).is_some() {
                return base.to_string();
            }
        }
    }
    String::new()
}

fn attached_target_type<'a>(game: &'a ConstructedGame, ent: &ConstructedEntity) -> &'a str {
    let Some(target_id) = ent
        .tags
        .get("ATTACHED")
        .and_then(|s| s.parse::<i32>().ok())
    else {
        return "";
    };
    game.entities
        .get(&target_id)
        .and_then(|t| t.tags.get("CARDTYPE").map(String::as_str))
        .unwrap_or("")
}

/// Compute active global effects for `player_id`, sorted by count descending then label.
#[must_use]
pub fn global_effects(
    game: &ConstructedGame,
    db: &CardDatabase,
    player_id: Option<i32>,
) -> Vec<GlobalEffect> {
    let Some(pid) = player_id else {
        return Vec::new();
    };

    let mut grouped: HashMap<String, GlobalEffect> = HashMap::new();
    for ent in game.entities.values() {
        if ent.zone() != Some(ZONE_PLAY)
            || ent.controller() != Some(pid)
            || ent.tags.get("CARDTYPE").map(String::as_str) != Some("ENCHANTMENT")
        {
            continue;
        }
        let Some(ref card_id) = ent.card_id else {
            continue;
        };
        if !GLOBAL_TARGETS.contains(&attached_target_type(game, ent)) {
            continue;
        }
        let Some(card) = db.get_by_card_id(card_id) else {
            continue;
        };
        if let Some(existing) = grouped.get_mut(card_id) {
            existing.count += 1;
        } else {
            let source_card_id = source_of(game, db, ent);
            let source_name = db
                .get_by_card_id(&source_card_id)
                .map(|c| c.name.clone())
                .unwrap_or_default();
            grouped.insert(
                card_id.clone(),
                GlobalEffect {
                    label: card.name.clone(),
                    card_id: card_id.clone(),
                    count: 1,
                    rarity: card.rarity.clone(),
                    source_card_id,
                    source_name,
                },
            );
        }
    }

    let mut out: Vec<GlobalEffect> = grouped.into_values().collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.label.cmp(&b.label)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::cards::CardInfo;

    #[test]
    fn detects_player_attached_enchantment_and_ignores_minion_buffs() {
        let mut db = CardDatabase::default();
        db.insert_card(CardInfo {
            card_id: "JAIL_430".into(),
            dbf_id: 1,
            name: "Soulbreaker Azalina".into(),
            card_type: "MINION".into(),
            rarity: "LEGENDARY".into(),
            ..Default::default()
        });
        db.insert_card(CardInfo {
            card_id: "JAIL_430e1".into(),
            dbf_id: 2,
            name: "Shattered Soul".into(),
            card_type: "ENCHANTMENT".into(),
            ..Default::default()
        });
        db.insert_card(CardInfo {
            card_id: "BUFF_01e".into(),
            dbf_id: 3,
            name: "Local Buff".into(),
            card_type: "ENCHANTMENT".into(),
            ..Default::default()
        });

        let mut game = ConstructedGame::default();
        game.entities.insert(
            2,
            ConstructedEntity {
                entity_id: 2,
                tags: HashMap::from([("CARDTYPE".into(), "PLAYER".into())]),
                ..Default::default()
            },
        );
        game.entities.insert(
            10,
            ConstructedEntity {
                entity_id: 10,
                tags: HashMap::from([("CARDTYPE".into(), "MINION".into())]),
                ..Default::default()
            },
        );
        game.entities.insert(
            50,
            ConstructedEntity {
                entity_id: 50,
                card_id: Some("JAIL_430e1".into()),
                tags: HashMap::from([
                    ("ZONE".into(), "PLAY".into()),
                    ("CONTROLLER".into(), "1".into()),
                    ("CARDTYPE".into(), "ENCHANTMENT".into()),
                    ("ATTACHED".into(), "2".into()),
                ]),
                ..Default::default()
            },
        );
        game.entities.insert(
            51,
            ConstructedEntity {
                entity_id: 51,
                card_id: Some("BUFF_01e".into()),
                tags: HashMap::from([
                    ("ZONE".into(), "PLAY".into()),
                    ("CONTROLLER".into(), "1".into()),
                    ("CARDTYPE".into(), "ENCHANTMENT".into()),
                    ("ATTACHED".into(), "10".into()),
                ]),
                ..Default::default()
            },
        );

        let effects = global_effects(&game, &db, Some(1));
        assert_eq!(effects.len(), 1);
        assert_eq!(effects[0].card_id, "JAIL_430e1");
        assert_eq!(effects[0].source_card_id, "JAIL_430");
        assert_eq!(effects[0].source_name, "Soulbreaker Azalina");
    }
}
