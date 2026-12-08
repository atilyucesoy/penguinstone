//! Opponent Secret candidates & conservative deduction.
//!
//! Ported from Cairn's `secrets.py` (MIT):
//! - Reads the hidden secret's `CLASS` tag (handles discovered/stolen off-class secrets)
//! - Excludes `QUEST` and `SIDEQUEST` entities sharing the `SECRET` zone
//! - Only auto-rules-out secrets when **exactly 1** secret is active and an
//!   unconditional observable trigger has occurred after the secret was played

use std::collections::{HashMap, HashSet};

use crate::constructed::state::{ConstructedEvent, ConstructedGame, ZONE_SECRET};
use crate::data::cards::CardDatabase;

/// Sets legal in Standard (updated on annual spring rotation — synced with Cairn).
pub const STANDARD_SETS: &[&str] = &[
    "CORE",
    "THE_LOST_CITY",
    "CATACLYSM",
    "TIME_TRAVEL",
    "EMERALD_DREAM",
    "ESCAPEFROM_VIOLET_HOLD",
];

const CLASSIC_SET: &str = "VANILLA";

/// Unconditional secret triggers safely observable in `Power.log`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TriggerKind {
    Spell,
    Minion,
    ThreeCards,
    TurnEnd,
}

fn known_trigger(card_id: &str) -> Option<TriggerKind> {
    match card_id {
        "CORE_EX1_287" => Some(TriggerKind::Spell),       // Counterspell
        "CORE_LOOT_101" => Some(TriggerKind::Minion),     // Explosive Runes
        "CORE_GIL_577" => Some(TriggerKind::ThreeCards),  // Rat Trap
        "END_024" => Some(TriggerKind::TurnEnd),          // Flames of Infinity
        _ => None,
    }
}

/// Numeric `TAG_CLASS` values occasionally logged instead of class names.
fn normalize_class(raw: &str) -> Option<&'static str> {
    match raw.trim().to_uppercase().as_str() {
        "DEATHKNIGHT" | "1" => Some("DEATHKNIGHT"),
        "DRUID" | "2" => Some("DRUID"),
        "HUNTER" | "3" => Some("HUNTER"),
        "MAGE" | "4" => Some("MAGE"),
        "PALADIN" | "5" => Some("PALADIN"),
        "PRIEST" | "6" => Some("PRIEST"),
        "ROGUE" | "7" => Some("ROGUE"),
        "SHAMAN" | "8" => Some("SHAMAN"),
        "WARLOCK" | "9" => Some("WARLOCK"),
        "WARRIOR" | "10" => Some("WARRIOR"),
        "DEMONHUNTER" | "14" => Some("DEMONHUNTER"),
        _ => None,
    }
}

/// A candidate secret that could currently be active for the opponent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretCandidate {
    pub name: String,
    pub cost: i32,
    pub card_id: String,
    pub ruled_out: bool,
    pub card_class: String,
}

/// Number of active secrets (excluding quests/sidequests) for `player_id`.
#[must_use]
pub fn secrets_in_play(game: &ConstructedGame, db: &CardDatabase, player_id: Option<i32>) -> usize {
    let Some(pid) = player_id else {
        return 0;
    };
    game.entities
        .values()
        .filter(|e| {
            e.zone() == Some(ZONE_SECRET)
                && e.controller() == Some(pid)
                && e.tags.get("QUEST").map(String::as_str) != Some("1")
                && e.tags.get("SIDEQUEST").map(String::as_str) != Some("1")
                && e.card_id
                    .as_deref()
                    .is_none_or(|cid| db.get_by_card_id(cid).is_some_and(|c| c.is_secret()))
        })
        .count()
}

/// Distinct classes of currently active secrets for `player_id` (reading the `CLASS` tag
/// on hidden entities, falling back to hero class if `CLASS` tag is absent).
#[must_use]
pub fn secret_classes_in_play(
    game: &ConstructedGame,
    db: &CardDatabase,
    player_id: Option<i32>,
) -> Vec<String> {
    let Some(pid) = player_id else {
        return Vec::new();
    };
    let mut classes = Vec::new();
    let hero_class = game
        .hero_card_id(pid)
        .and_then(|hid| db.get_by_card_id(hid))
        .map(|c| c.card_class.clone());

    for e in game.entities.values() {
        if e.zone() != Some(ZONE_SECRET) || e.controller() != Some(pid) {
            continue;
        }
        if e.tags.get("QUEST").map(String::as_str) == Some("1")
            || e.tags.get("SIDEQUEST").map(String::as_str) == Some("1")
        {
            continue;
        }
        if let Some(cid) = e.card_id.as_deref() {
            if let Some(card) = db.get_by_card_id(cid) {
                if !card.is_secret() {
                    continue;
                }
            }
        }
        let cls = e
            .tags
            .get("CLASS")
            .and_then(|c| normalize_class(c))
            .map(String::from)
            .or_else(|| {
                e.card_id
                    .as_deref()
                    .and_then(|cid| db.get_by_card_id(cid))
                    .map(|c| c.card_class.clone())
            })
            .or_else(|| hero_class.clone());

        if let Some(c) = cls {
            if !c.is_empty() && !classes.contains(&c) {
                classes.push(c);
            }
        }
    }
    classes
}

fn secret_set_legal(set: &str, format_type: Option<&str>) -> bool {
    match format_type {
        Some("FT_CLASSIC") => set == CLASSIC_SET,
        Some("FT_WILD") => set != CLASSIC_SET,
        // Default / FT_STANDARD
        _ => STANDARD_SETS.contains(&set),
    }
}

/// Compute opponent secret candidates, including conservative auto-deduction and manual cross-offs.
#[must_use]
pub fn opponent_secret_candidates(
    game: &ConstructedGame,
    db: &CardDatabase,
    local_player_id: Option<i32>,
    manually_ruled_out: &HashSet<String>,
) -> Vec<SecretCandidate> {
    let Some(local) = local_player_id else {
        return Vec::new();
    };
    let Some(opp_id) = game.opponent_player_id(local) else {
        return Vec::new();
    };

    let active_count = secrets_in_play(game, db, Some(opp_id));
    if active_count == 0 {
        return Vec::new();
    }

    let classes = secret_classes_in_play(game, db, Some(opp_id));
    if classes.is_empty() {
        return Vec::new();
    }

    // Determine which triggers happened since the latest secret was played
    // (only safe to auto-rule-out when exactly 1 secret is active).
    let mut observed_triggers: HashSet<TriggerKind> = HashSet::new();
    if active_count == 1 {
        let last_secret_idx = game.events.iter().rposition(|ev| {
            matches!(ev, ConstructedEvent::Play { player_id, entity_id, .. }
                if *player_id == Some(opp_id)
                && game.entities.get(entity_id).is_some_and(|e| e.zone() == Some(ZONE_SECRET)))
        });
        let start = last_secret_idx.map(|i| i + 1).unwrap_or(0);
        let mut plays_per_turn: HashMap<i32, usize> = HashMap::new();
        let mut secret_play_turn = 0i32;
        if let Some(idx) = last_secret_idx {
            if let ConstructedEvent::Play { turn, .. } = game.events[idx] {
                secret_play_turn = turn;
            }
        }
        for ev in &game.events[start..] {
            if let ConstructedEvent::Play {
                player_id,
                card_id,
                turn,
                ..
            } = ev
            {
                if *player_id == Some(local) {
                    if let Some(cid) = card_id.as_deref() {
                        if let Some(card) = db.get_by_card_id(cid) {
                            match card.card_type.as_str() {
                                "SPELL" => {
                                    observed_triggers.insert(TriggerKind::Spell);
                                }
                                "MINION" => {
                                    observed_triggers.insert(TriggerKind::Minion);
                                }
                                _ => {}
                            }
                        }
                    }
                    let count = plays_per_turn.entry(*turn).or_insert(0);
                    *count += 1;
                    if *count >= 3 {
                        observed_triggers.insert(TriggerKind::ThreeCards);
                    }
                }
            }
        }
        if secret_play_turn > 0 && game.turns >= secret_play_turn + 2 {
            observed_triggers.insert(TriggerKind::TurnEnd);
        }
    }

    // Deduplicate secrets by name within the format (avoid CORE + legacy duplicates)
    let mut seen_names: HashSet<(String, String)> = HashSet::new();
    let mut candidates = Vec::new();
    for card in db.iter() {
        if !card.collectible || !card.is_secret() {
            continue;
        }
        if !secret_set_legal(&card.set, game.format_type.as_deref()) {
            continue;
        }
        let matching_class = classes
            .iter()
            .find(|c| card.belongs_to_class(c))
            .cloned();
        let Some(cls) = matching_class else {
            continue;
        };
        if !seen_names.insert((cls.clone(), card.name.clone())) {
            continue;
        }
        let auto_ruled = known_trigger(&card.card_id)
            .is_some_and(|trig| observed_triggers.contains(&trig));
        let ruled_out = auto_ruled || manually_ruled_out.contains(&card.card_id);
        candidates.push(SecretCandidate {
            name: card.name.clone(),
            cost: card.cost.unwrap_or(0),
            card_id: card.card_id.clone(),
            ruled_out,
            card_class: cls,
        });
    }

    candidates.sort_by(|a, b| {
        a.ruled_out
            .cmp(&b.ruled_out)
            .then_with(|| a.card_class.cmp(&b.card_class))
            .then_with(|| a.cost.cmp(&b.cost))
            .then_with(|| a.name.cmp(&b.name))
    });
    candidates
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constructed::state::ConstructedEntity;
    use crate::data::cards::CardInfo;

    #[test]
    fn lists_candidates_for_hidden_secret_class_and_ignores_quests() {
        let mut db = CardDatabase::default();
        db.insert_card(CardInfo {
            card_id: "CORE_EX1_287".into(),
            dbf_id: 1,
            name: "Counterspell".into(),
            card_type: "SPELL".into(),
            set: "CORE".into(),
            cost: Some(3),
            card_class: "MAGE".into(),
            collectible: true,
            mechanics: vec!["SECRET".into()],
            ..Default::default()
        });
        db.insert_card(CardInfo {
            card_id: "CORE_LOOT_101".into(),
            dbf_id: 2,
            name: "Explosive Runes".into(),
            card_type: "SPELL".into(),
            set: "CORE".into(),
            cost: Some(3),
            card_class: "MAGE".into(),
            collectible: true,
            mechanics: vec!["SECRET".into()],
            ..Default::default()
        });

        let mut game = ConstructedGame::default();
        game.format_type = Some("FT_STANDARD".into());
        game.player_names.insert(1, "Me#1".into());
        game.player_names.insert(2, "Opp#2".into());
        // Hidden MAGE secret played by opponent
        game.entities.insert(
            70,
            ConstructedEntity {
                entity_id: 70,
                tags: HashMap::from([
                    ("ZONE".into(), "SECRET".into()),
                    ("CONTROLLER".into(), "2".into()),
                    ("CLASS".into(), "MAGE".into()),
                ]),
                ..Default::default()
            },
        );
        // Quest in SECRET zone must not count as a secret
        game.entities.insert(
            71,
            ConstructedEntity {
                entity_id: 71,
                tags: HashMap::from([
                    ("ZONE".into(), "SECRET".into()),
                    ("CONTROLLER".into(), "2".into()),
                    ("QUEST".into(), "1".into()),
                ]),
                ..Default::default()
            },
        );

        assert_eq!(secrets_in_play(&game, &db, Some(2)), 1);
        let cands = opponent_secret_candidates(&game, &db, Some(1), &HashSet::new());
        assert_eq!(cands.len(), 2);
        assert!(cands.iter().all(|c| !c.ruled_out));
    }
}
