//! Game tags used by Hearthstone entities.
//!
//! Tags are key-value pairs that define entity properties.
//! This module contains only the BG-relevant subset of tags.

use std::fmt;

/// Game tags relevant to Battlegrounds tracking.
///
/// These tags are parsed from Power.log and used to track
/// entity state changes during gameplay.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GameTag {
    /// Entity ID
    EntityId,
    /// Card database ID
    CardId,
    /// Zone the entity is in (hand, play, deck, etc.)
    Zone,
    /// Position within the zone
    ZonePosition,
    /// Controller (player) of the entity
    Controller,
    /// Current health
    Health,
    /// Maximum health
    MaxHealth,
    /// Attack value
    Atk,
    /// Current armor
    Armor,
    /// Damage taken (health = base_health - damage)
    Damage,
    /// Current turn number
    Turn,
    /// Game state/step
    Step,
    /// Next step in the game
    NextStep,
    /// Current player
    CurrentPlayer,
    /// Player ID
    PlayerId,
    /// Whether entity has taunt
    Taunt,
    /// Whether entity has divine shield
    DivineShield,
    /// Whether entity has windfury
    Windfury,
    /// Whether entity has poisonous
    Poisonous,
    /// Whether entity has reborn
    Reborn,
    /// Whether entity is golden (premium)
    Premium,
    /// Battlegrounds player hero card ID
    PlayerHeroCardId,
    /// Battlegrounds player tech level (tavern tier)
    PlayerTechLevel,
    /// Battlegrounds player triple reward count
    PlayerTripleRewardCount,
    /// Battlegrounds player leaderboard place
    PlayerLeaderboardPlace,
    /// Number of minions player has killed
    NumMinionsPlayerKilledThisTurn,
    /// Bacon dummy flag
    BaconDummy,
    /// Board visual state (1 = Shop/Recruit, 2 = Combat)
    BoardVisualState,
    /// Next opponent player ID (for Battlegrounds combat)
    NextOpponentPlayerId,
    /// Player's play state (PLAYING=1, LOSING=2, WON=4, LOST=5, TIED=6, DISCONNECTED=7, CONCEDED=8)
    PlayState,
    /// Whether entity has cleave
    Cleave,
    /// Whether entity has stealth
    Stealth,
    /// Whether entity has venomous
    Venomous,
    /// Enchantment attachment (links enchantment entity to its parent)
    Attachment,
    /// Enchantment attached to: the entity id this enchantment applies to
    /// (the ATTACHED tag on the enchantment entity).
    Attached,
    /// TAG_SCRIPT_DATA_NUM_1 (per-card script parameter, e.g. buff value)
    ScriptDataNum1,
    /// TAG_SCRIPT_DATA_NUM_2 (per-card script parameter, e.g. buff value)
    ScriptDataNum2,
    /// Unrecognized tag, carrying the raw tag name (or numeric ID as string)
    /// so distinct unknown tags don't collide in entity tag maps.
    Unknown(Box<str>),
}

impl GameTag {
    /// Parse a tag from its string name (as seen in logs).
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name {
            "ENTITY_ID" => Self::EntityId,
            "CARDTYPE" | "CARD_ID" => Self::CardId,
            "ZONE" => Self::Zone,
            "ZONE_POSITION" => Self::ZonePosition,
            "CONTROLLER" => Self::Controller,
            "HEALTH" => Self::Health,
            "MAX_HEALTH" => Self::MaxHealth,
            "ATK" => Self::Atk,
            "ARMOR" => Self::Armor,
            "DAMAGE" => Self::Damage,
            "TURN" => Self::Turn,
            "STEP" => Self::Step,
            "NEXT_STEP" => Self::NextStep,
            "CURRENT_PLAYER" => Self::CurrentPlayer,
            "PLAYER_ID" => Self::PlayerId,
            "TAUNT" => Self::Taunt,
            "DIVINE_SHIELD" => Self::DivineShield,
            "WINDFURY" => Self::Windfury,
            "POISONOUS" => Self::Poisonous,
            "REBORN" => Self::Reborn,
            "PREMIUM" => Self::Premium,
            "PLAYER_HERO_CARD_ID" => Self::PlayerHeroCardId,
            "PLAYER_TECH_LEVEL" => Self::PlayerTechLevel,
            "PLAYER_TRIPLE_REWARD_COUNT" => Self::PlayerTripleRewardCount,
            "PLAYER_LEADERBOARD_PLACE" => Self::PlayerLeaderboardPlace,
            "NUM_MINIONS_PLAYER_KILLED_THIS_TURN" => Self::NumMinionsPlayerKilledThisTurn,
            "BACON_DUMMY" => Self::BaconDummy,
            "BOARD_VISUAL_STATE" => Self::BoardVisualState,
            "NEXT_OPPONENT_PLAYER_ID" => Self::NextOpponentPlayerId,
            "PLAYSTATE" => Self::PlayState,
            "CLEAVE" => Self::Cleave,
            "STEALTH" => Self::Stealth,
            "VENOMOUS" => Self::Venomous,
            "ATTACHMENT" => Self::Attachment,
            "ATTACHED" => Self::Attached,
            "TAG_SCRIPT_DATA_NUM_1" => Self::ScriptDataNum1,
            "TAG_SCRIPT_DATA_NUM_2" => Self::ScriptDataNum2,
            _ => {
                // Numeric tag names are parsed by ID (logs sometimes emit raw ids)
                if let Ok(id) = name.parse::<i32>() {
                    Self::from_id(id)
                } else {
                    Self::Unknown(name.into())
                }
            }
        }
    }

    /// Parse a tag from its numeric ID.
    #[must_use]
    pub fn from_id(id: i32) -> Self {
        match id {
            53 => Self::EntityId,
            48 => Self::Zone,
            49 => Self::ZonePosition,
            50 => Self::Controller,
            45 => Self::Health,
            271 => Self::MaxHealth,
            47 => Self::Atk,
            292 => Self::Armor,
            44 => Self::Damage,
            20 => Self::Turn,
            89 => Self::Step,
            198 => Self::NextStep,
            23 => Self::CurrentPlayer,
            30 => Self::PlayerId,
            190 => Self::Taunt,
            194 => Self::DivineShield,
            189 => Self::Windfury,
            363 => Self::Poisonous,
            463 => Self::Reborn,
            12 => Self::Premium,
            2128 => Self::PlayerTechLevel,
            2062 => Self::PlayerLeaderboardPlace,
            478 => Self::BoardVisualState,
            1360 => Self::NextOpponentPlayerId,
            17 => Self::PlayState,
            334 => Self::Cleave,
            191 => Self::Stealth,
            397 => Self::Venomous,
            324 => Self::Attachment,
            1256 => Self::Attached,
            _ => Self::Unknown(id.to_string().into()),
        }
    }
}

impl fmt::Display for GameTag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(name) => write!(f, "Unknown({name})"),
            _ => write!(f, "{self:?}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tag_from_name() {
        assert_eq!(GameTag::from_name("ZONE"), GameTag::Zone);
        assert_eq!(GameTag::from_name("HEALTH"), GameTag::Health);
        assert_eq!(GameTag::from_name("TAUNT"), GameTag::Taunt);
    }

    #[test]
    fn test_tag_from_id() {
        assert_eq!(GameTag::from_id(48), GameTag::Zone);
        assert_eq!(GameTag::from_id(45), GameTag::Health);
        assert_eq!(GameTag::from_id(190), GameTag::Taunt);
    }

    #[test]
    fn test_unknown_tag() {
        assert!(matches!(
            GameTag::from_name("NONEXISTENT"),
            GameTag::Unknown(_)
        ));
        assert!(matches!(
            GameTag::from_id(99999),
            GameTag::Unknown(name) if &*name == "99999"
        ));
    }

    #[test]
    fn test_unknown_tags_are_distinguishable() {
        // Distinct unknown tag names must not collide (last-write-wins bug)
        let a = GameTag::from_name("SOME_UNKNOWN_TAG_A");
        let b = GameTag::from_name("SOME_UNKNOWN_TAG_B");
        assert_ne!(a, b);
        assert_eq!(a, GameTag::from_name("SOME_UNKNOWN_TAG_A"));
    }

    #[test]
    fn test_numeric_tag_names_parse_by_id() {
        assert_eq!(GameTag::from_name("190"), GameTag::Taunt);
        assert_eq!(GameTag::from_name("2128"), GameTag::PlayerTechLevel);
        assert_eq!(GameTag::from_name("99999"), GameTag::from_id(99999));
    }

    #[test]
    fn test_combat_simulator_keywords_parse() {
        assert_eq!(GameTag::from_name("CLEAVE"), GameTag::Cleave);
        assert_eq!(GameTag::from_name("STEALTH"), GameTag::Stealth);
        assert_eq!(GameTag::from_name("VENOMOUS"), GameTag::Venomous);
        assert_eq!(GameTag::from_name("ATTACHMENT"), GameTag::Attachment);
        assert_eq!(GameTag::from_name("ATTACHED"), GameTag::Attached);
        assert_eq!(GameTag::from_id(1256), GameTag::Attached);
        assert_eq!(GameTag::from_id(334), GameTag::Cleave);
        assert_eq!(GameTag::from_id(191), GameTag::Stealth);
        assert_eq!(GameTag::from_id(397), GameTag::Venomous);
        assert_eq!(GameTag::from_id(324), GameTag::Attachment);
    }
}

#[cfg(test)]
mod from_name_tests {
    use super::*;

    #[test]
    fn test_all_tag_names() {
        assert_eq!(GameTag::from_name("ENTITY_ID"), GameTag::EntityId);
        assert_eq!(GameTag::from_name("CARDTYPE"), GameTag::CardId);
        assert_eq!(GameTag::from_name("CARD_ID"), GameTag::CardId);
        assert_eq!(GameTag::from_name("ZONE_POSITION"), GameTag::ZonePosition);
        assert_eq!(GameTag::from_name("CONTROLLER"), GameTag::Controller);
        assert_eq!(GameTag::from_name("MAX_HEALTH"), GameTag::MaxHealth);
        assert_eq!(GameTag::from_name("ATK"), GameTag::Atk);
        assert_eq!(GameTag::from_name("ARMOR"), GameTag::Armor);
        assert_eq!(GameTag::from_name("DAMAGE"), GameTag::Damage);
        assert_eq!(GameTag::from_name("TURN"), GameTag::Turn);
        assert_eq!(GameTag::from_name("STEP"), GameTag::Step);
        assert_eq!(GameTag::from_name("NEXT_STEP"), GameTag::NextStep);
        assert_eq!(GameTag::from_name("CURRENT_PLAYER"), GameTag::CurrentPlayer);
        assert_eq!(GameTag::from_name("PLAYER_ID"), GameTag::PlayerId);
        assert_eq!(GameTag::from_name("DIVINE_SHIELD"), GameTag::DivineShield);
        assert_eq!(GameTag::from_name("WINDFURY"), GameTag::Windfury);
        assert_eq!(GameTag::from_name("POISONOUS"), GameTag::Poisonous);
        assert_eq!(GameTag::from_name("REBORN"), GameTag::Reborn);
        assert_eq!(GameTag::from_name("PREMIUM"), GameTag::Premium);
        assert_eq!(
            GameTag::from_name("PLAYER_HERO_CARD_ID"),
            GameTag::PlayerHeroCardId
        );
        assert_eq!(
            GameTag::from_name("PLAYER_TECH_LEVEL"),
            GameTag::PlayerTechLevel
        );
        assert_eq!(
            GameTag::from_name("PLAYER_TRIPLE_REWARD_COUNT"),
            GameTag::PlayerTripleRewardCount
        );
        assert_eq!(
            GameTag::from_name("PLAYER_LEADERBOARD_PLACE"),
            GameTag::PlayerLeaderboardPlace
        );
        assert_eq!(
            GameTag::from_name("NUM_MINIONS_PLAYER_KILLED_THIS_TURN"),
            GameTag::NumMinionsPlayerKilledThisTurn
        );
        assert_eq!(GameTag::from_name("BACON_DUMMY"), GameTag::BaconDummy);
        assert_eq!(
            GameTag::from_name("BOARD_VISUAL_STATE"),
            GameTag::BoardVisualState
        );
        assert_eq!(
            GameTag::from_name("NEXT_OPPONENT_PLAYER_ID"),
            GameTag::NextOpponentPlayerId
        );
        assert_eq!(GameTag::from_name("PLAYSTATE"), GameTag::PlayState);
    }
}

#[cfg(test)]
mod from_id_tests {
    use super::*;

    #[test]
    fn test_all_tag_ids() {
        assert_eq!(GameTag::from_id(53), GameTag::EntityId);
        assert_eq!(GameTag::from_id(49), GameTag::ZonePosition);
        assert_eq!(GameTag::from_id(50), GameTag::Controller);
        assert_eq!(GameTag::from_id(271), GameTag::MaxHealth);
        assert_eq!(GameTag::from_id(47), GameTag::Atk);
        assert_eq!(GameTag::from_id(292), GameTag::Armor);
        assert_eq!(GameTag::from_id(44), GameTag::Damage);
        assert_eq!(GameTag::from_id(20), GameTag::Turn);
        assert_eq!(GameTag::from_id(89), GameTag::Step);
        assert_eq!(GameTag::from_id(198), GameTag::NextStep);
        assert_eq!(GameTag::from_id(23), GameTag::CurrentPlayer);
        assert_eq!(GameTag::from_id(30), GameTag::PlayerId);
        assert_eq!(GameTag::from_id(194), GameTag::DivineShield);
        assert_eq!(GameTag::from_id(189), GameTag::Windfury);
        assert_eq!(GameTag::from_id(363), GameTag::Poisonous);
        assert_eq!(GameTag::from_id(463), GameTag::Reborn);
        assert_eq!(GameTag::from_id(12), GameTag::Premium);
        assert_eq!(GameTag::from_id(2128), GameTag::PlayerTechLevel);
        assert_eq!(GameTag::from_id(2062), GameTag::PlayerLeaderboardPlace);
        assert_eq!(GameTag::from_id(478), GameTag::BoardVisualState);
        assert_eq!(GameTag::from_id(17), GameTag::PlayState);
    }

    #[test]
    fn test_unknown_id_preserves_value() {
        let tag = GameTag::from_id(12345);
        match tag {
            GameTag::Unknown(id) => assert_eq!(&*id, "12345"),
            other => panic!("Expected Unknown(12345), got {:?}", other),
        }
    }
}

#[cfg(test)]
mod display_tests {
    use super::*;

    #[test]
    fn test_display_known_tag() {
        assert_eq!(format!("{}", GameTag::Zone), "Zone");
        assert_eq!(format!("{}", GameTag::Health), "Health");
        assert_eq!(format!("{}", GameTag::Taunt), "Taunt");
        assert_eq!(format!("{}", GameTag::DivineShield), "DivineShield");
    }

    #[test]
    fn test_display_unknown_tag() {
        assert_eq!(
            format!("{}", GameTag::Unknown("999".into())),
            "Unknown(999)"
        );
        assert_eq!(format!("{}", GameTag::Unknown("x".into())), "Unknown(x)");
    }
}
