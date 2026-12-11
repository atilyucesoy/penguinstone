//! Typed opponent board snapshot.
//!
//! Extracted from the `battle_input` JSON the sim mapper already produced
//! for the combat-odds simulator (reuse, don't re-parse game state) and
//! serialized as JSON for the SQLite `minions` column.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// The Battlegrounds ghost hero card id (Kel'Thuzad; see
/// [`crate::core::game_state::GHOST_HERO_CARD_ID`]) and the matching
/// [`is_ghost_hero`] checker, re-exported for callers of the
/// opponent-board API.
pub use crate::core::game_state::{GHOST_HERO_CARD_ID, is_ghost_hero};

/// One minion as seen at combat start, in board order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MinionSnapshot {
    /// Hearthstone card id (e.g. `TB_BaconShop_HERO_11`).
    pub card_id: String,
    pub attack: i64,
    /// Health after damage subtraction (already clamped by the mapper).
    pub health: i64,
    pub golden: bool,
    pub taunt: bool,
    pub divine_shield: bool,
    pub poisonous: bool,
    pub venomous: bool,
    pub windfury: bool,
    pub reborn: bool,
    pub cleave: bool,
    pub stealth: bool,
    /// Zero-based position left → right within the captured board.
    pub board_position: usize,
}

/// Per-opponent board snapshot at combat start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardSnapshot {
    /// Tracker game id (parsed from the `CREATE_GAME` log timestamp).
    pub game_id: String,
    /// Opponent player number (leaderboard number, not entity id).
    pub player_number: i32,
    pub hero_card_id: String,
    /// Hero health + armor (matches the mapper's `hpLeft`).
    pub hp_left: i64,
    /// Battlegrounds turn the snapshot was captured at (staleness label).
    pub turn: u32,
    pub minions: Vec<MinionSnapshot>,
    /// Wall-clock capture time.
    pub captured_at: DateTime<Utc>,
}

impl BoardSnapshot {
    /// Extract the opponent side (`opponentBoard`) of a
    /// [`crate::services::sim_mapper::build_battle_input`] result.
    ///
    /// Returns `None` when the input lacks hero or board data — the caller
    /// logs and moves on; values are never guessed.
    #[must_use]
    pub fn from_battle_input(
        battle_input: &serde_json::Value,
        game_id: &str,
        player_number: i32,
        turn: u32,
    ) -> Option<Self> {
        let side = &battle_input["opponentBoard"];
        let hero_card_id = side["player"]["cardId"].as_str()?.to_owned();
        // Reject Bob's Tavern bartender placeholder (not a real opponent board).
        if hero_card_id.is_empty()
            || hero_card_id.contains("HERO_PH")
            || hero_card_id.contains("Bartender")
        {
            return None;
        }
        let hp_left = side["player"]["hpLeft"].as_i64()?;
        let board = side["board"].as_array()?;

        let minions = board
            .iter()
            .enumerate()
            .filter_map(|(position, m)| {
                Some(MinionSnapshot {
                    card_id: m["cardId"].as_str()?.to_owned(),
                    attack: m["attack"].as_i64()?,
                    health: m["health"].as_i64()?,
                    golden: m["golden"].as_bool().unwrap_or(false),
                    taunt: m["taunt"].as_bool().unwrap_or(false),
                    divine_shield: m["divineShield"].as_bool().unwrap_or(false),
                    poisonous: m["poisonous"].as_bool().unwrap_or(false),
                    venomous: m["venomous"].as_bool().unwrap_or(false),
                    windfury: m["windfury"].as_bool().unwrap_or(false),
                    reborn: m["reborn"].as_bool().unwrap_or(false),
                    cleave: m["cleave"].as_bool().unwrap_or(false),
                    stealth: m["stealth"].as_bool().unwrap_or(false),
                    board_position: position,
                })
            })
            .collect();

        Some(Self {
            game_id: game_id.to_owned(),
            player_number,
            hero_card_id,
            hp_left,
            turn,
            minions,
            captured_at: Utc::now(),
        })
    }

    /// Compact summary for debug lines (mirrors `sim_input_summary` style).
    #[must_use]
    pub fn summary(&self) -> String {
        format!(
            "player {} hero {} hp {} turn {} — {} minions{}",
            self.player_number,
            self.hero_card_id,
            self.hp_left,
            self.turn,
            self.minions.len(),
            self.minions
                .first()
                .map(|m| format!(", first [{} {}/{}]", m.card_id, m.attack, m.health))
                .unwrap_or_default(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_json_roundtrip() {
        let json = serde_json::json!({
            "opponentBoard": {
                "player": { "cardId": "TB_BaconShop_HERO_22", "hpLeft": 40 },
                "board": [
                    { "cardId": "M_A", "attack": 3, "health": 2, "taunt": true, "golden": true },
                    { "cardId": "M_B", "attack": 1, "health": 7, "divineShield": true }
                ]
            }
        });
        let snapshot = BoardSnapshot::from_battle_input(&json, "g", 4, 12).expect("snapshot");
        assert_eq!(snapshot.minions[0].board_position, 0);
        assert_eq!(snapshot.minions[1].board_position, 1);
        assert!(snapshot.minions[1].divine_shield);
        assert!(!snapshot.minions[1].taunt);

        // Serde round-trip: the JSON stored in SQLite must deserialize back
        // to the identical snapshot (modulo the capture timestamp).
        let mut stored = snapshot.clone();
        let raw = serde_json::to_string(&stored).expect("serialize");
        let parsed: BoardSnapshot = serde_json::from_str(&raw).expect("deserialize");
        stored.captured_at = parsed.captured_at;
        assert_eq!(stored, parsed);
        // Example stored shape (camelCase):
        // {"gameId":"g","playerNumber":4,"heroCardId":"TB_BaconShop_HERO_22",
        //  "hpLeft":40,"turn":12,"minions":[{"cardId":"M_A","attack":3,
        //  "health":2,"golden":true,"taunt":true,...,"boardPosition":0}],
        //  "capturedAt":"..."}
    }

    #[test]
    fn missing_hero_or_board_yields_none() {
        assert!(BoardSnapshot::from_battle_input(&serde_json::json!({}), "g", 1, 1).is_none());
        assert!(
            BoardSnapshot::from_battle_input(
                &serde_json::json!({ "opponentBoard": { "player": { "cardId": "H" } } }),
                "g",
                1,
                1
            )
            .is_none()
        );
    }
}
