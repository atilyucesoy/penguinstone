//! Opponent archetype detection from deck-originated played cards.
//!
//! Ported from Cairn's `archetypes.py` (MIT):
//! - Generated/discovered cards (`CREATOR` / `DISPLAYED_CREATOR`) are strictly ignored
//!   so a Thief Priest stealing a Rafaam is never mislabeled as Rafaam Warlock.
//! - Uses optional user-pasted reference decklists first, falling back to verifiable
//!   signature cards.

use std::collections::HashSet;

use crate::constructed::deckstring::decode_deckstring;
use crate::constructed::state::{ConstructedEvent, ConstructedGame};
use crate::data::cards::CardDatabase;

/// User-supplied reference decklist for opponent archetype matching.
#[derive(Debug, Clone)]
pub struct ReferenceArchetype {
    pub name: String,
    pub card_class: String,
    pub card_ids: HashSet<String>,
}

impl ReferenceArchetype {
    /// Build a reference archetype from a Blizzard deckstring.
    #[must_use]
    pub fn from_deckstring(name: String, deckstring: &str, db: &CardDatabase) -> Option<Self> {
        let decoded = decode_deckstring(deckstring).ok()?;
        let hero_class = decoded
            .heroes
            .first()
            .and_then(|&dbf| db.get_by_dbf_id(dbf))
            .map(|c| c.card_class.clone())
            .unwrap_or_default();
        let card_ids: HashSet<String> = decoded
            .cards
            .iter()
            .filter_map(|&(dbf, _)| db.dbf_id_to_card_id(dbf).map(String::from))
            .collect();
        if hero_class.is_empty() || card_ids.is_empty() {
            return None;
        }
        Some(Self {
            name,
            card_class: hero_class,
            card_ids,
        })
    }
}

/// Verifiable signature cards per class (ordered most-specific first; synced with Cairn).
const SIGNATURES: &[(&str, &[(&str, &[&str])])] = &[
    (
        "WARLOCK",
        &[
            ("Rafaam", &["TIME_005", "JAIL_509"]),
            ("Curses", &["TLC_451", "CATA_496", "JAIL_511"]),
        ],
    ),
    (
        "PRIEST",
        &[
            ("Azalina", &["JAIL_430"]),
            ("Medivh", &["TIME_890", "CATA_308"]),
        ],
    ),
    (
        "HUNTER",
        &[
            ("Arcane", &["JAIL_881"]),
            ("Beasts", &["TLC_830", "TIME_609"]),
            ("Tol'vir", &["CATA_560"]),
        ],
    ),
    (
        "DRUID",
        &[
            ("Spiders", &["JAIL_872"]),
            ("Amirdrassil", &["FIR_907"]),
        ],
    ),
    (
        "DEATHKNIGHT",
        &[
            ("Pterrordax", &["TLC_436"]),
            ("Ghouls", &["JAIL_440"]),
        ],
    ),
];

/// Cards played by `player_id` that genuinely originated from their deck (not created).
#[must_use]
pub fn deck_origin_card_ids(game: &ConstructedGame, player_id: Option<i32>) -> HashSet<String> {
    let Some(pid) = player_id else {
        return HashSet::new();
    };
    let mut seen = HashSet::new();
    for ev in &game.events {
        let ConstructedEvent::Play {
            player_id: Some(p),
            entity_id,
            card_id: Some(cid),
            ..
        } = ev
        else {
            continue;
        };
        if *p != pid {
            continue;
        }
        let created = game
            .entities
            .get(entity_id)
            .and_then(|e| e.creator_entity_id())
            .is_some();
        if !created {
            seen.insert(cid.clone());
        }
    }
    seen
}

/// Detect the opponent's archetype label (`""` if unknown).
#[must_use]
pub fn detect_archetype(
    game: &ConstructedGame,
    player_id: Option<i32>,
    klass: Option<&str>,
    refs: &[ReferenceArchetype],
) -> String {
    let Some(klass) = klass.filter(|k| !k.is_empty()) else {
        return String::new();
    };
    let played = deck_origin_card_ids(game, player_id);
    if played.is_empty() {
        return String::new();
    }

    // 1. User reference decklists for this class (require >= 4 matching deck cards and unique lead)
    let class_refs: Vec<&ReferenceArchetype> = refs
        .iter()
        .filter(|r| r.card_class.eq_ignore_ascii_case(klass))
        .collect();
    if !class_refs.is_empty() {
        let mut scored: Vec<(&str, usize)> = class_refs
            .iter()
            .map(|r| (r.name.as_str(), played.intersection(&r.card_ids).count()))
            .filter(|&(_, score)| score >= 4)
            .collect();
        scored.sort_by(|a, b| b.1.cmp(&a.1));
        if scored.len() == 1 || (scored.len() >= 2 && scored[0].1 > scored[1].1) {
            return scored[0].0.to_string();
        }
        return String::new();
    }

    // 2. Signature fallback
    for &(sig_class, entries) in SIGNATURES {
        if sig_class.eq_ignore_ascii_case(klass) {
            for &(label, sig_cards) in entries {
                if sig_cards.iter().any(|&c| played.contains(c)) {
                    return label.to_string();
                }
            }
        }
    }

    String::new()
}

/// Format display class name from Hearthstone class token.
#[must_use]
pub fn pretty_class_name(klass: &str) -> &str {
    match klass {
        "DEATHKNIGHT" => "Death Knight",
        "DEMONHUNTER" => "Demon Hunter",
        "DRUID" => "Druid",
        "HUNTER" => "Hunter",
        "MAGE" => "Mage",
        "PALADIN" => "Paladin",
        "PRIEST" => "Priest",
        "ROGUE" => "Rogue",
        "SHAMAN" => "Shaman",
        "WARLOCK" => "Warlock",
        "WARRIOR" => "Warrior",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constructed::state::ConstructedEntity;
    use std::collections::HashMap;

    #[test]
    fn ignores_created_signature_cards() {
        let mut game = ConstructedGame::default();
        game.entities.insert(
            100,
            ConstructedEntity {
                entity_id: 100,
                card_id: Some("TIME_005".into()),
                tags: HashMap::from([("CREATOR".into(), "50".into())]),
                ..Default::default()
            },
        );
        game.events.push(ConstructedEvent::Play {
            player_id: Some(2),
            entity_id: 100,
            card_id: Some("TIME_005".into()),
            turn: 6,
        });
        assert_eq!(detect_archetype(&game, Some(2), Some("WARLOCK"), &[]), "");

        // Genuine deck-originated Rafaam triggers detection
        game.entities.insert(
            101,
            ConstructedEntity {
                entity_id: 101,
                card_id: Some("TIME_005".into()),
                ..Default::default()
            },
        );
        game.events.push(ConstructedEvent::Play {
            player_id: Some(2),
            entity_id: 101,
            card_id: Some("TIME_005".into()),
            turn: 7,
        });
        assert_eq!(
            detect_archetype(&game, Some(2), Some("WARLOCK"), &[]),
            "Rafaam"
        );
    }
}
