//! Power.log parser for Hearthstone.
//!
//! Parses log lines into structured events that can be used
//! to track game state.

use lazy_static::lazy_static;
use regex::Regex;
use thiserror::Error;

use crate::core::entity::EntityId;
use crate::core::game_tag::GameTag;

/// Errors that can occur during log parsing.
#[derive(Debug, Error)]
pub enum ParseError {
    #[error("Invalid log line format: {0}")]
    InvalidFormat(String),

    #[error("Unknown event type: {0}")]
    UnknownEvent(String),
}

/// Result type for parsing operations.
pub type Result<T> = std::result::Result<T, ParseError>;

/// A hero choice available during hero selection.
#[derive(Debug, Clone, PartialEq)]
pub struct HeroChoice {
    /// Entity ID of the hero
    pub entity_id: EntityId,
    /// Card ID (e.g., "TB_BaconShop_HERO_67")
    pub card_id: String,
    /// Hero name (e.g., "Captain Hooktusk")
    pub name: String,
}

/// Lifecycle events - game creation and initialization.
#[derive(Debug, Clone, PartialEq)]
pub enum LifecycleEvent {
    /// A new game has started.
    CreateGame { game_entity_id: EntityId },

    /// Game entity tag (at game start).
    GameEntity {
        entity_id: EntityId,
        tags: Vec<(GameTag, i32)>,
    },
}

/// Entity events - creation, revelation, and tag changes.
#[derive(Debug, Clone, PartialEq)]
pub enum EntityEvent {
    /// A new entity has been created.
    Full {
        entity_id: EntityId,
        card_id: Option<String>,
        tags: Vec<(GameTag, i32)>,
    },

    /// An entity has been revealed/shown.
    Show {
        entity_id: EntityId,
        card_id: String,
        tags: Vec<(GameTag, i32)>,
    },

    /// A tag value has changed.
    TagChange {
        entity_id: EntityId,
        tag: GameTag,
        value: i32,
    },

    /// A `TAG_CHANGE` addressed to a *named* entity (battle-tag form,
    /// e.g. `TAG_CHANGE Entity=moandip#2455 tag=4212 value=1`). Power.log
    /// uses this form for player-entity counters (gold spent, pirates
    /// summoned, trinket script data ...); the controller resolves `name`
    /// via the battle-tag registry ([`PlayerEvent::BattleTag`]).
    TagChangeNamed {
        /// The raw entity name from the log (battle tag).
        name: String,
        /// The changed tag.
        tag: GameTag,
        /// The new value.
        value: i32,
    },

    /// A `BOARD_VISUAL_STATE` tag change on the game entity, tagged by its
    /// source stream.
    ///
    /// Both `GameState` and `PowerTaskList` debug streams emit this tag; the
    /// `GameState` stream is the state authority (server-resolved fight) while
    /// `PowerTaskList` flips back to the shop only when the player stops
    /// watching the combat (client animation queue). The controller uses the
    /// distinction to build the odds panel's separate UI combat window.
    BoardVisualStateTag {
        value: i32,
        /// Came from `PowerTaskList.DebugPrintPower` (vs `GameState`).
        power_task_list: bool,
    },
}

/// Player events - player creation and hero selection.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    /// A player entity has been created.
    Player {
        entity_id: EntityId,
        player_id: i32,
        name: String,
        /// Blizzard account hi part (for HSReplay API)
        account_hi: Option<u64>,
        /// Blizzard account lo part (for HSReplay API)
        account_lo: Option<u64>,
    },

    /// Hero choices are available (hero selection phase started).
    HeroChoicesAvailable {
        /// Available hero choices
        choices: Vec<HeroChoice>,
    },

    /// A battle tag was announced for a player id
    /// (`GameState.DebugPrintGame() - PlayerID=6, PlayerName=moandip#2455`).
    ///
    /// Power.log addresses player entities in `TAG_CHANGE` lines either by
    /// bracketed entity id or by their raw battle tag (e.g.
    /// `TAG_CHANGE Entity=moandip#2455 tag=4212 value=1`); this event carries
    /// the battle-tag → player-id registry entries needed to resolve them.
    BattleTag {
        /// The player id (`PlayerID`, matches `BgPlayer::player_number`).
        player_id: i32,
        /// The raw battle tag, e.g. `moandip#2455`.
        name: String,
    },

    /// A hero was selected by the player.
    HeroSelected {
        /// Entity ID of the selected hero
        entity_id: EntityId,
        /// Card ID of the selected hero
        card_id: String,
    },
}

/// Block events - action block boundaries.
#[derive(Debug, Clone, PartialEq)]
pub enum BlockEvent {
    /// A block of actions has started.
    Start {
        block_type: String,
        entity_id: EntityId,
    },

    /// A block of actions has ended.
    End,
}

/// Events parsed from Power.log.
#[derive(Debug, Clone, PartialEq)]
pub enum LogEvent {
    /// Lifecycle events (game creation, initialization).
    Lifecycle(LifecycleEvent),

    /// Entity events (creation, revelation, tag changes).
    Entity(EntityEvent),

    /// Player events (player creation, hero selection).
    Player(PlayerEvent),

    /// Block events (action boundaries).
    Block(BlockEvent),

    /// Line couldn't be parsed (stored for debugging).
    Unknown(String),
}

lazy_static! {
    // CREATE_GAME GameEntity EntityID=1
    static ref CREATE_GAME_RE: Regex = Regex::new(
        r"CREATE_GAME"
    ).expect("invalid regex: CREATE_GAME_RE");

    // GameEntity EntityID=1
    static ref GAME_ENTITY_RE: Regex = Regex::new(
        r"GameEntity EntityID=(\d+)"
    ).expect("invalid regex: GAME_ENTITY_RE");

    // Player EntityID=2 PlayerID=1 GameAccountId=[hi=144115198130930503 lo=123456789]
    static ref PLAYER_RE: Regex = Regex::new(
        r"Player EntityID=(\d+) PlayerID=(\d+)(?: GameAccountId=\[hi=(\d+) lo=(\d+)\])?"
    ).expect("invalid regex: PLAYER_RE");

    // FULL_ENTITY - Creating ID=4 CardID=TB_BaconShop_HERO_01
    static ref FULL_ENTITY_RE: Regex = Regex::new(
        r"FULL_ENTITY - Creating ID=(\d+)(?: CardID=(\S+))?"
    ).expect("invalid regex: FULL_ENTITY_RE");

    // SHOW_ENTITY - Updating Entity=[entityName=UNKNOWN ENTITY [cardType=INVALID] id=5 zone=DECK zonePos=0 cardId= player=1] CardID=CS2_092
    static ref SHOW_ENTITY_RE: Regex = Regex::new(
        r"SHOW_ENTITY - Updating Entity=.*?id=(\d+).*?CardID=(\S+)"
    ).expect("invalid regex: SHOW_ENTITY_RE");

    // CHANGE_ENTITY - Updating Entity=[entityName=Lesser Trinket id=321 zone=PLAY
    // zonePos=0 cardId=BG30_Trinket_1st player=8] CardID=BG30_MagicItem_420
    //
    // In-place entity transformation (trinket pickup renames the placeholder,
    // golden minion upgrades, ...): updates the card id then applies a tag
    // block, exactly like SHOW_ENTITY. Without handling it the trinket entity
    // keeps its placeholder card id forever.
    static ref CHANGE_ENTITY_RE: Regex = Regex::new(
        r"CHANGE_ENTITY - Updating Entity=(?:\[.*?id=(\d+).*?\]|(\d+)) CardID=(\S+)"
    ).expect("invalid regex: CHANGE_ENTITY_RE");

    // TAG_CHANGE Entity=[entityName=GameEntity id=1 zone=PLAY zonePos=0 cardId= player=1] tag=STEP value=BEGIN_MULLIGAN
    // TAG_CHANGE Entity=2 tag=MULLIGAN_STATE value=DONE
    // TAG_CHANGE Entity=GameEntity tag=STEP value=BEGIN_MULLIGAN  (named entity without brackets)
    // TAG_CHANGE Entity=moandip#2455 tag=4212 value=1  (battle-tag named player entity)
    static ref TAG_CHANGE_RE: Regex = Regex::new(
        r"TAG_CHANGE Entity=(?:\[.*?id=(\d+).*?\]|(\d+)|GameEntity|(\S+)) tag=(\w+) value=(\S+)"
    ).expect("invalid regex: TAG_CHANGE_RE");

    // GameState.DebugPrintGame() - PlayerID=6, PlayerName=moandip#2455
    static ref PLAYER_BATTLETAG_RE: Regex = Regex::new(
        r"GameState\.DebugPrintGame\(\) - PlayerID=(\d+), PlayerName=(\S+)"
    ).expect("invalid regex: PLAYER_BATTLETAG_RE");

    // BLOCK_START BlockType=TRIGGER Entity=[entityName=BaconShopBob id=3 zone=PLAY zonePos=0 cardId=TB_BaconShop_HERO_PH player=1]
    static ref BLOCK_START_RE: Regex = Regex::new(
        r"BLOCK_START BlockType=(\w+) Entity=(?:\[.*?id=(\d+).*?\]|(\d+))"
    ).expect("invalid regex: BLOCK_START_RE");

    // BLOCK_END
    static ref BLOCK_END_RE: Regex = Regex::new(
        r"BLOCK_END"
    ).expect("invalid regex: BLOCK_END_RE");

    // tag=ZONE value=HAND (inside entity blocks)
    static ref TAG_RE: Regex = Regex::new(
        r"tag=(\w+) value=(\S+)"
    ).expect("invalid regex: TAG_RE");

    // Entity choice header: id=1 Player=TestPlayer#1234 TaskList=7 ChoiceType=MULLIGAN CountMin=1 CountMax=1
    static ref ENTITY_CHOICES_HEADER_RE: Regex = Regex::new(
        r"id=\d+.*ChoiceType=MULLIGAN"
    ).expect("invalid regex: ENTITY_CHOICES_HEADER_RE");

    // Entity choice entry: Entities[0]=[entityName=Captain Hooktusk id=81 zone=HAND zonePos=1 cardId=TB_BaconShop_HERO_67 player=7]
    static ref ENTITY_CHOICES_ENTRY_RE: Regex = Regex::new(
        r"Entities\[\d+\]=\[entityName=(.*?) id=(\d+).*?cardId=(\S+)"
    ).expect("invalid regex: ENTITY_CHOICES_ENTRY_RE");

    // Chosen entity: m_chosenEntities[0]=[entityName=Tin-o-Mechano id=83 zone=HAND zonePos=4 cardId=BG24_HERO_204_SKIN_C player=7]
    static ref CHOSEN_ENTITY_RE: Regex = Regex::new(
        r"m_chosenEntities\[\d+\]=\[entityName=(.*?) id=(\d+).*?cardId=(\S+)"
    ).expect("invalid regex: CHOSEN_ENTITY_RE");
}

/// Parser for Power.log lines.
#[derive(Debug, Default)]
pub struct LogParser {
    /// Lines accumulated for multi-line entities.
    pending_lines: Vec<(String, bool)>,
    /// Current entity being built (for multi-line parsing).
    current_entity: Option<PendingEntity>,
    /// Hero choices being accumulated during mulligan.
    pending_hero_choices: Option<Vec<HeroChoice>>,
}

#[derive(Debug)]
struct PendingEntity {
    entity_id: EntityId,
    card_id: Option<String>,
    tags: Vec<(GameTag, i32)>,
    is_show_entity: bool,
}

impl LogParser {
    /// Creates a new log parser.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses a single log line into an event.
    ///
    /// Returns `None` for lines that are part of a multi-line block
    /// or don't represent a meaningful event.
    pub fn parse_line(&mut self, line: &str) -> Option<LogEvent> {
        let line = line.trim();

        // Skip empty lines
        if line.is_empty() {
            return None;
        }

        // Check for battle-tag announcements (GameState.DebugPrintGame)
        if line.contains("DebugPrintGame()")
            && let Some(caps) = PLAYER_BATTLETAG_RE.captures(line)
        {
            return Some(LogEvent::Player(PlayerEvent::BattleTag {
                player_id: caps.get(1)?.as_str().parse().ok()?,
                name: caps.get(2)?.as_str().to_string(),
            }));
        }

        // Check for hero choice lines (DebugPrintEntityChoices, SendChoices)
        if let Some(event) = self.parse_entity_choices_line(line) {
            return Some(event);
        }

        // Check for hero selection (SendChoices)
        if let Some(event) = self.parse_send_choices_line(line) {
            return Some(event);
        }

        // Skip non-Power lines
        // We parse both GameState.DebugPrintPower and PowerTaskList.DebugPrintPower
        // GameState contains the "source of truth", PowerTaskList contains duplicates
        let is_game_state = line.contains("GameState.DebugPrintPower");
        let is_power_task_list = line.contains("PowerTaskList.DebugPrintPower");

        if !is_game_state && !is_power_task_list {
            return None;
        }

        // Extract the actual content after the prefix
        let content = Self::extract_content(line)?;

        // Check if we're accumulating a multi-line entity
        if let Some(ref mut pending) = self.current_entity {
            if content.starts_with("tag=") {
                // This is a tag line for the current entity
                if let Some((tag, value)) = Self::parse_tag_line(content) {
                    pending.tags.push((tag, value));
                }
                return None;
            } else {
                // End of the entity block, emit it
                // Safety: We're inside `if let Some(ref mut pending) = self.current_entity`
                // so take() will always return Some
                let entity = self.current_entity.take().expect("current_entity was Some");
                let event = if entity.is_show_entity {
                    LogEvent::Entity(EntityEvent::Show {
                        entity_id: entity.entity_id,
                        card_id: entity.card_id.unwrap_or_default(),
                        tags: entity.tags,
                    })
                } else {
                    LogEvent::Entity(EntityEvent::Full {
                        entity_id: entity.entity_id,
                        card_id: entity.card_id,
                        tags: entity.tags,
                    })
                };

                // Also parse the current line
                if self.parse_content(content, is_power_task_list).is_some() {
                    // We have two events; emit the first one, store the second
                    // For simplicity, we'll just return the entity event
                    // The next call will re-parse this line
                    self.pending_lines
                        .push((content.to_string(), is_power_task_list));
                }

                return Some(event);
            }
        }

        // Check if there are pending lines to process first. The queued line
        // is returned as the event, but the CURRENT raw line must not be
        // discarded: it is queued behind so every line is parsed exactly once
        // (used to drop interleaved lines during catch-up, which lost whole
        // FULL_ENTITY blocks — e.g. the local hero — and with them the
        // entity's CONTROLLER tag).
        if !self.pending_lines.is_empty() {
            let (pending, pending_ptl) = self.pending_lines.remove(0);
            if let Some(event) = self.parse_content(&pending, pending_ptl) {
                if self.parse_content(content, is_power_task_list).is_some() {
                    self.pending_lines
                        .push((content.to_string(), is_power_task_list));
                }
                return Some(event);
            }
        }

        self.parse_content(content, is_power_task_list)
    }

    fn extract_content(line: &str) -> Option<&str> {
        // Power log lines look like:
        // D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     TAG_CHANGE Entity=...
        // D 12:34:56.7890123 GameState.DebugPrintPower() -     TAG_CHANGE Entity=...
        // Note: There are typically leading spaces after " - " that we need to trim

        // Try GameState first (primary source), then PowerTaskList
        let prefixes = ["GameState.DebugPrintPower", "PowerTaskList.DebugPrintPower"];

        for prefix in prefixes {
            if let Some(idx) = line.find(prefix) {
                // Find the content after the method call
                if let Some(dash_idx) = line[idx..].find(" - ") {
                    let content = &line[idx + dash_idx + 3..];
                    return Some(content.trim_start());
                }
                if let Some(paren_idx) = line[idx..].find(") ") {
                    let content = &line[idx + paren_idx + 2..];
                    return Some(content.trim_start());
                }
            }
        }
        None
    }

    fn parse_content(&mut self, content: &str, power_task_list: bool) -> Option<LogEvent> {
        // Try each pattern in order of likelihood

        // TAG_CHANGE (most common)
        if let Some(caps) = TAG_CHANGE_RE.captures(content) {
            // Entity can be: [...]id=X[...], numeric ID, "GameEntity" (which is
            // always entity 1), or a raw battle tag (player entities).
            let tag_name = caps.get(4)?.as_str();
            let value_str = caps.get(5)?.as_str();
            let value = Self::parse_value(value_str);
            let tag = GameTag::from_name(tag_name);

            if tag_name == "BOARD_VISUAL_STATE" {
                return Some(LogEvent::Entity(EntityEvent::BoardVisualStateTag {
                    value,
                    power_task_list,
                }));
            }

            if let Some(name) = caps.get(3) {
                return Some(LogEvent::Entity(EntityEvent::TagChangeNamed {
                    name: name.as_str().to_string(),
                    tag,
                    value,
                }));
            }

            let entity_id: EntityId = caps
                .get(1)
                .or_else(|| caps.get(2))
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(1); // GameEntity case - always entity_id 1

            return Some(LogEvent::Entity(EntityEvent::TagChange {
                entity_id,
                tag,
                value,
            }));
        }

        // FULL_ENTITY
        if let Some(caps) = FULL_ENTITY_RE.captures(content) {
            let entity_id: EntityId = caps.get(1)?.as_str().parse().ok()?;
            let card_id = caps.get(2).map(|m| m.as_str().to_string());

            // Start accumulating tags
            self.current_entity = Some(PendingEntity {
                entity_id,
                card_id,
                tags: Vec::new(),
                is_show_entity: false,
            });
            return None;
        }

        // SHOW_ENTITY
        if let Some(caps) = SHOW_ENTITY_RE.captures(content) {
            let entity_id: EntityId = caps.get(1)?.as_str().parse().ok()?;
            let card_id = caps.get(2)?.as_str().to_string();

            self.current_entity = Some(PendingEntity {
                entity_id,
                card_id: Some(card_id),
                tags: Vec::new(),
                is_show_entity: true,
            });
            return None;
        }

        // CHANGE_ENTITY (in-place card id transformation, same tag-block shape
        // as SHOW_ENTITY)
        if let Some(caps) = CHANGE_ENTITY_RE.captures(content) {
            let entity_id: EntityId = caps.get(1).or_else(|| caps.get(2))?.as_str().parse().ok()?;
            let card_id = caps.get(3)?.as_str().to_string();

            self.current_entity = Some(PendingEntity {
                entity_id,
                card_id: Some(card_id),
                tags: Vec::new(),
                is_show_entity: true,
            });
            return None;
        }

        // BLOCK_START
        if let Some(caps) = BLOCK_START_RE.captures(content) {
            let block_type = caps.get(1)?.as_str().to_string();
            let entity_id: EntityId = caps
                .get(2)
                .or_else(|| caps.get(3))
                .and_then(|m| m.as_str().parse().ok())
                .unwrap_or(0);

            return Some(LogEvent::Block(BlockEvent::Start {
                block_type,
                entity_id,
            }));
        }

        // BLOCK_END
        if BLOCK_END_RE.is_match(content) {
            return Some(LogEvent::Block(BlockEvent::End));
        }

        // CREATE_GAME
        if CREATE_GAME_RE.is_match(content) {
            return Some(LogEvent::Lifecycle(LifecycleEvent::CreateGame {
                game_entity_id: 1,
            }));
        }

        // GameEntity
        if let Some(caps) = GAME_ENTITY_RE.captures(content) {
            let entity_id: EntityId = caps.get(1)?.as_str().parse().ok()?;
            return Some(LogEvent::Lifecycle(LifecycleEvent::GameEntity {
                entity_id,
                tags: Vec::new(),
            }));
        }

        // Player
        if let Some(caps) = PLAYER_RE.captures(content) {
            let entity_id: EntityId = caps.get(1)?.as_str().parse().ok()?;
            let player_id: i32 = caps.get(2)?.as_str().parse().ok()?;
            let account_hi: Option<u64> = caps.get(3).and_then(|m| m.as_str().parse().ok());
            let account_lo: Option<u64> = caps.get(4).and_then(|m| m.as_str().parse().ok());
            return Some(LogEvent::Player(PlayerEvent::Player {
                entity_id,
                player_id,
                name: String::new(), // Name is usually in a separate field
                account_hi,
                account_lo,
            }));
        }

        None
    }

    fn parse_tag_line(line: &str) -> Option<(GameTag, i32)> {
        let caps = TAG_RE.captures(line)?;
        let tag_name = caps.get(1)?.as_str();
        let value_str = caps.get(2)?.as_str();
        let value = Self::parse_value(value_str);
        let tag = GameTag::from_name(tag_name);
        Some((tag, value))
    }

    fn parse_value(s: &str) -> i32 {
        // Try to parse as integer first
        if let Ok(n) = s.parse::<i32>() {
            return n;
        }

        // Handle known string values
        match s {
            // CardType values (real Power.log writes these as names, e.g.
            // `tag=CARDTYPE value=MINION`, which must not collapse to 0 —
            // board-minion detection depends on MINION = 4). Values we
            // cannot pin down stay 0; consumers filter on exact known ids.
            // CardType values
            "GAME" => 1,
            "PLAYER" => 2,
            "HERO" => 3,
            "MINION" => 4,
            "SPELL" => 5,
            "ENCHANTMENT" => 6,
            "WEAPON" => 7,
            "HERO_POWER" => 10,
            "BATTLEGROUND_TRINKET" => 44,
            // Zone values
            "PLAY" => 1,
            "HAND" => 2,
            "DECK" => 3,
            "GRAVEYARD" => 4,
            "SETASIDE" => 5,
            "SECRET" => 6,
            "REMOVEDFROMGAME" => 7,
            // Step values (game phases)
            "BEGIN_MULLIGAN" => 1,
            "MAIN_BEGIN" => 2,
            "MAIN_READY" => 5,
            "MAIN_START_TRIGGERS" => 6,
            "MAIN_START" => 7,
            "MAIN_ACTION" => 8,
            "MAIN_COMBAT" => 9,
            "MAIN_END" => 10,
            "MAIN_CLEANUP" => 11,
            "MAIN_NEXT" => 12,
            "FINAL_WRAPUP" => 13,
            "FINAL_GAMEOVER" => 14,
            // PlayState values: Power.log writes the end of a game as
            // `tag=PLAYSTATE value=LOST` (or WON/CONCEDED); without these
            // the game end parsed as 0 and was silently dropped.
            "PLAYING" => 1,
            "WINNING" => 2,
            "LOSING" => 3,
            "WON" => 4,
            "LOST" => 5,
            "TIED" => 6,
            "DISCONNECTED" => 7,
            "CONCEDED" => 8,
            // Boolean values
            "True" | "true" | "TRUE" => 1,
            "False" | "false" | "FALSE" => 0,
            _ => 0,
        }
    }

    /// Parse hero choice lines from GameState.DebugPrintEntityChoices()
    /// Returns Some(HeroChoicesAvailable) when all choices have been collected.
    fn parse_entity_choices_line(&mut self, line: &str) -> Option<LogEvent> {
        // Check if this is an EntityChoices line
        if !line.contains("GameState.DebugPrintEntityChoices()") {
            // If we were accumulating choices but got a non-EntityChoices line,
            // emit the collected choices
            if let Some(choices) = self.pending_hero_choices.take()
                && !choices.is_empty()
            {
                return Some(LogEvent::Player(PlayerEvent::HeroChoicesAvailable {
                    choices,
                }));
            }
            return None;
        }

        // Extract content after " - "
        let content = if let Some(idx) = line.find(" - ") {
            line[idx + 3..].trim()
        } else {
            return None;
        };

        // Check for header line with ChoiceType=MULLIGAN
        if ENTITY_CHOICES_HEADER_RE.is_match(content) {
            // Start accumulating hero choices
            self.pending_hero_choices = Some(Vec::new());
            return None;
        }

        // Check for entity entry line: Entities[N]=[entityName=... id=X ... cardId=Y]
        if let Some(caps) = ENTITY_CHOICES_ENTRY_RE.captures(content) {
            if let Some(ref mut choices) = self.pending_hero_choices {
                let name = caps.get(1)?.as_str().to_string();
                let entity_id: EntityId = caps.get(2)?.as_str().parse().ok()?;
                let card_id = caps.get(3)?.as_str().to_string();

                choices.push(HeroChoice {
                    entity_id,
                    card_id,
                    name,
                });
            }
            return None;
        }

        // Check if we've finished collecting entries (Source= line or other)
        // The choices will be emitted when we see a non-EntityChoices line
        None
    }

    /// Parse hero selection from GameState.SendChoices()
    fn parse_send_choices_line(&mut self, line: &str) -> Option<LogEvent> {
        // Check if this is a SendChoices line with a chosen entity
        if !line.contains("GameState.SendChoices()") {
            return None;
        }

        // Look for m_chosenEntities[0]=[...] pattern
        // e.g., m_chosenEntities[0]=[entityName=Tin-o-Mechano id=83 zone=HAND zonePos=4 cardId=BG24_HERO_204_SKIN_C player=7]
        if !line.contains("m_chosenEntities[") {
            return None;
        }

        // Extract content after " - "
        let content = if let Some(idx) = line.find(" - ") {
            line[idx + 3..].trim()
        } else {
            return None;
        };

        // Parse the chosen entity
        // m_chosenEntities[0]=[entityName=... id=X ... cardId=Y]
        if let Some(caps) = CHOSEN_ENTITY_RE.captures(content) {
            let entity_id: EntityId = caps.get(2)?.as_str().parse().ok()?;
            let card_id = caps.get(3)?.as_str().to_string();

            return Some(LogEvent::Player(PlayerEvent::HeroSelected {
                entity_id,
                card_id,
            }));
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_tag_change() {
        let mut parser = LogParser::new();
        let line = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     TAG_CHANGE Entity=2 tag=ZONE value=HAND";

        let event = parser.parse_line(line);
        assert!(matches!(
            event,
            Some(LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 2,
                tag: GameTag::Zone,
                value: 2, // HAND = 2
            }))
        ));
    }

    #[test]
    fn test_parse_tag_change_with_entity_block() {
        let mut parser = LogParser::new();
        let line = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     TAG_CHANGE Entity=[entityName=GameEntity id=1 zone=PLAY zonePos=0 cardId= player=1] tag=STEP value=5";

        let event = parser.parse_line(line);
        assert!(matches!(
            event,
            Some(LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 1,
                tag: GameTag::Step,
                value: 5,
            }))
        ));
    }

    #[test]
    fn test_parse_create_game() {
        let mut parser = LogParser::new();
        let line = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() - CREATE_GAME";

        let event = parser.parse_line(line);
        assert!(matches!(
            event,
            Some(LogEvent::Lifecycle(LifecycleEvent::CreateGame { .. }))
        ));
    }

    #[test]
    fn test_parse_block_start() {
        let mut parser = LogParser::new();
        let line = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     BLOCK_START BlockType=TRIGGER Entity=[entityName=BaconShopBob id=3 zone=PLAY zonePos=0 cardId=TB_BaconShop_HERO_PH player=1] EffectCardId= EffectIndex=0 Target=0 SubOption=-1";

        let event = parser.parse_line(line);
        assert!(matches!(
            event,
            Some(LogEvent::Block(BlockEvent::Start {
                block_type,
                entity_id: 3,
            })) if block_type == "TRIGGER"
        ));
    }

    #[test]
    fn test_parse_block_end() {
        let mut parser = LogParser::new();
        let line = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     BLOCK_END";

        let event = parser.parse_line(line);
        assert!(matches!(event, Some(LogEvent::Block(BlockEvent::End))));
    }

    #[test]
    fn test_skip_non_power_lines() {
        let mut parser = LogParser::new();

        assert!(parser.parse_line("").is_none());
        assert!(parser.parse_line("Some other log line").is_none());
        assert!(
            parser
                .parse_line("D 12:34:56 Zone.ChangeZone() - ...")
                .is_none()
        );
    }

    #[test]
    fn test_parse_value() {
        assert_eq!(LogParser::parse_value("42"), 42);
        assert_eq!(LogParser::parse_value("HAND"), 2);
        assert_eq!(LogParser::parse_value("PLAY"), 1);
        assert_eq!(LogParser::parse_value("True"), 1);
        assert_eq!(LogParser::parse_value("False"), 0);
    }
}

#[cfg(test)]
mod game_entity_tests {
    use super::*;

    #[test]
    fn test_parse_game_entity_tag_change() {
        let mut parser = LogParser::new();

        // Test GameEntity (named entity without brackets)
        let line = "D 20:45:39.4166022 PowerTaskList.DebugPrintPower() -     TAG_CHANGE Entity=GameEntity tag=STEP value=BEGIN_MULLIGAN";
        let event = parser.parse_line(line);

        match event {
            Some(LogEvent::Entity(EntityEvent::TagChange {
                entity_id,
                tag,
                value: _,
            })) => {
                assert_eq!(entity_id, 1, "GameEntity should map to entity_id 1");
                assert_eq!(tag, GameTag::Step);
            }
            other => panic!("Expected TagChange, got {:?}", other),
        }
    }

    #[test]
    fn test_parse_board_visual_state() {
        let mut parser = LogParser::new();

        let line = "D 20:46:57.5953666 PowerTaskList.DebugPrintPower() -     TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=2";
        let event = parser.parse_line(line);

        match event {
            Some(LogEvent::Entity(EntityEvent::BoardVisualStateTag {
                value: 2,
                power_task_list: true,
            })) => {}
            other => panic!("Expected BoardVisualStateTag, got {:?}", other),
        }

        let line = "D 20:46:57.5953666 GameState.DebugPrintPower() -     TAG_CHANGE Entity=GameEntity tag=BOARD_VISUAL_STATE value=1";
        let event = parser.parse_line(line);

        match event {
            Some(LogEvent::Entity(EntityEvent::BoardVisualStateTag {
                value: 1,
                power_task_list: false,
            })) => {}
            other => panic!("Expected GameState BoardVisualStateTag, got {:?}", other),
        }
    }
}

#[cfg(test)]
mod multi_line_entity_tests {
    use super::*;

    #[test]
    fn test_full_entity_with_tags() {
        let mut parser = LogParser::new();

        // First line starts the FULL_ENTITY block
        let line1 = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     FULL_ENTITY - Creating ID=42 CardID=TB_BaconShop_HERO_01";
        let result1 = parser.parse_line(line1);
        assert!(
            result1.is_none(),
            "FULL_ENTITY should not emit immediately, it waits for tags"
        );

        // Add some tag lines
        let tag1 =
            "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -         tag=ZONE value=PLAY";
        let result2 = parser.parse_line(tag1);
        assert!(result2.is_none(), "Tag lines should accumulate");

        let tag2 =
            "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -         tag=HEALTH value=40";
        let result3 = parser.parse_line(tag2);
        assert!(result3.is_none(), "Tag lines should accumulate");

        // End with a different line (e.g., TAG_CHANGE) to flush the entity
        let line_end = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     TAG_CHANGE Entity=1 tag=TURN value=1";
        let result4 = parser.parse_line(line_end);

        // Should emit the FULL_ENTITY event
        match result4 {
            Some(LogEvent::Entity(EntityEvent::Full {
                entity_id,
                card_id,
                tags,
            })) => {
                assert_eq!(entity_id, 42);
                assert_eq!(card_id, Some("TB_BaconShop_HERO_01".to_string()));
                assert_eq!(tags.len(), 2);
                assert!(tags.contains(&(GameTag::Zone, 1))); // PLAY = 1
                assert!(tags.contains(&(GameTag::Health, 40)));
            }
            other => panic!("Expected FullEntity, got {:?}", other),
        }
    }

    #[test]
    fn test_full_entity_without_card_id() {
        let mut parser = LogParser::new();

        // FULL_ENTITY without CardID
        let line1 =
            "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     FULL_ENTITY - Creating ID=99";
        let result1 = parser.parse_line(line1);
        assert!(result1.is_none());

        // End the entity block
        let line_end = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     BLOCK_END";
        let result2 = parser.parse_line(line_end);

        match result2 {
            Some(LogEvent::Entity(EntityEvent::Full {
                entity_id,
                card_id,
                tags,
            })) => {
                assert_eq!(entity_id, 99);
                assert!(card_id.is_none());
                assert!(tags.is_empty());
            }
            other => panic!("Expected FullEntity, got {:?}", other),
        }
    }

    #[test]
    fn test_show_entity_with_tags() {
        let mut parser = LogParser::new();

        // SHOW_ENTITY line
        let line1 = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     SHOW_ENTITY - Updating Entity=[entityName=UNKNOWN ENTITY [cardType=INVALID] id=123 zone=DECK zonePos=0 cardId= player=1] CardID=CS2_092";
        let result1 = parser.parse_line(line1);
        assert!(result1.is_none(), "SHOW_ENTITY should not emit immediately");

        // Add tags
        let tag1 = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -         tag=ATK value=5";
        let result2 = parser.parse_line(tag1);
        assert!(result2.is_none());

        let tag2 =
            "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -         tag=HEALTH value=3";
        let result3 = parser.parse_line(tag2);
        assert!(result3.is_none());

        // End with different line
        let line_end = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     BLOCK_END";
        let result4 = parser.parse_line(line_end);

        match result4 {
            Some(LogEvent::Entity(EntityEvent::Show {
                entity_id,
                card_id,
                tags,
            })) => {
                assert_eq!(entity_id, 123);
                assert_eq!(card_id, "CS2_092");
                assert_eq!(tags.len(), 2);
                assert!(tags.contains(&(GameTag::Atk, 5)));
                assert!(tags.contains(&(GameTag::Health, 3)));
            }
            other => panic!("Expected ShowEntity, got {:?}", other),
        }
    }
}

#[cfg(test)]
mod extract_content_tests {
    use super::*;

    #[test]
    fn test_extract_content_game_state() {
        let line = "D 12:34:56.7890123 GameState.DebugPrintPower() -     TAG_CHANGE Entity=1 tag=ZONE value=PLAY";
        let content = LogParser::extract_content(line);
        assert_eq!(content, Some("TAG_CHANGE Entity=1 tag=ZONE value=PLAY"));
    }

    #[test]
    fn test_extract_content_power_task_list() {
        let line = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     BLOCK_START BlockType=PLAY Entity=5";
        let content = LogParser::extract_content(line);
        assert_eq!(content, Some("BLOCK_START BlockType=PLAY Entity=5"));
    }

    #[test]
    fn test_extract_content_without_dash() {
        // Some lines might use ") " instead of " - "
        let line = "D 12:34:56.7890123 GameState.DebugPrintPower() CREATE_GAME";
        let content = LogParser::extract_content(line);
        assert_eq!(content, Some("CREATE_GAME"));
    }

    #[test]
    fn test_extract_content_no_prefix() {
        let line = "Some random line without Power prefix";
        let content = LogParser::extract_content(line);
        assert!(content.is_none());
    }
}

#[cfg(test)]
mod parse_value_tests {
    use super::*;

    #[test]
    fn test_parse_value_zones() {
        assert_eq!(LogParser::parse_value("PLAY"), 1);
        assert_eq!(LogParser::parse_value("HAND"), 2);
        assert_eq!(LogParser::parse_value("DECK"), 3);
        assert_eq!(LogParser::parse_value("GRAVEYARD"), 4);
        assert_eq!(LogParser::parse_value("SETASIDE"), 5);
        assert_eq!(LogParser::parse_value("SECRET"), 6);
        assert_eq!(LogParser::parse_value("REMOVEDFROMGAME"), 7);
    }

    #[test]
    fn test_parse_value_booleans() {
        assert_eq!(LogParser::parse_value("True"), 1);
        assert_eq!(LogParser::parse_value("true"), 1);
        assert_eq!(LogParser::parse_value("TRUE"), 1);
        assert_eq!(LogParser::parse_value("False"), 0);
        assert_eq!(LogParser::parse_value("false"), 0);
        assert_eq!(LogParser::parse_value("FALSE"), 0);
    }

    #[test]
    fn test_parse_value_numbers() {
        assert_eq!(LogParser::parse_value("0"), 0);
        assert_eq!(LogParser::parse_value("1"), 1);
        assert_eq!(LogParser::parse_value("-5"), -5);
        assert_eq!(LogParser::parse_value("12345"), 12345);
    }

    #[test]
    fn test_parse_value_unknown() {
        assert_eq!(LogParser::parse_value("UNKNOWN_VALUE"), 0);
        assert_eq!(LogParser::parse_value("SomeRandomString"), 0);
    }

    #[test]
    fn test_parse_value_step_phases() {
        // These are the critical STEP values for BG phase detection
        assert_eq!(LogParser::parse_value("BEGIN_MULLIGAN"), 1);
        assert_eq!(LogParser::parse_value("MAIN_READY"), 5);
        assert_eq!(LogParser::parse_value("MAIN_START_TRIGGERS"), 6);
        assert_eq!(LogParser::parse_value("MAIN_START"), 7);
        assert_eq!(LogParser::parse_value("MAIN_ACTION"), 8);
        assert_eq!(LogParser::parse_value("MAIN_END"), 10);
        assert_eq!(LogParser::parse_value("MAIN_CLEANUP"), 11);
        assert_eq!(LogParser::parse_value("MAIN_NEXT"), 12);
        assert_eq!(LogParser::parse_value("FINAL_GAMEOVER"), 14);
    }
}

#[cfg(test)]
mod game_entity_block_tests {
    use super::*;

    #[test]
    fn test_parse_game_entity_line() {
        let mut parser = LogParser::new();
        let line = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     GameEntity EntityID=1";

        let event = parser.parse_line(line);
        match event {
            Some(LogEvent::Lifecycle(LifecycleEvent::GameEntity { entity_id, tags })) => {
                assert_eq!(entity_id, 1);
                assert!(tags.is_empty());
            }
            other => panic!("Expected GameEntity, got {:?}", other),
        }
    }

    #[test]
    fn test_parse_player_entity() {
        let mut parser = LogParser::new();
        let line = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     Player EntityID=2 PlayerID=1 GameAccountId=[hi=144115198130930503 lo=123456789]";

        let event = parser.parse_line(line);
        match event {
            Some(LogEvent::Player(PlayerEvent::Player {
                entity_id,
                player_id,
                name,
                account_hi,
                account_lo,
            })) => {
                assert_eq!(entity_id, 2);
                assert_eq!(player_id, 1);
                assert!(name.is_empty()); // Name is not in the log line
                assert_eq!(account_hi, Some(144115198130930503));
                assert_eq!(account_lo, Some(123456789));
            }
            other => panic!("Expected Player, got {:?}", other),
        }
    }

    #[test]
    fn test_parse_player_entity_without_account_id() {
        let mut parser = LogParser::new();
        // Older log format without GameAccountId
        let line =
            "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     Player EntityID=3 PlayerID=2";

        let event = parser.parse_line(line);
        match event {
            Some(LogEvent::Player(PlayerEvent::Player {
                entity_id,
                player_id,
                name,
                account_hi,
                account_lo,
            })) => {
                assert_eq!(entity_id, 3);
                assert_eq!(player_id, 2);
                assert!(name.is_empty());
                assert_eq!(account_hi, None);
                assert_eq!(account_lo, None);
            }
            other => panic!("Expected Player, got {:?}", other),
        }
    }
}

#[cfg(test)]
mod block_start_tests {
    use super::*;

    #[test]
    fn test_block_start_with_numeric_entity() {
        let mut parser = LogParser::new();
        let line = "D 12:34:56.7890123 PowerTaskList.DebugPrintPower() -     BLOCK_START BlockType=ATTACK Entity=42";

        let event = parser.parse_line(line);
        match event {
            Some(LogEvent::Block(BlockEvent::Start {
                block_type,
                entity_id,
            })) => {
                assert_eq!(block_type, "ATTACK");
                assert_eq!(entity_id, 42);
            }
            other => panic!("Expected BlockStart, got {:?}", other),
        }
    }
}

#[cfg(test)]
mod hero_choice_tests {
    use super::*;

    #[test]
    fn test_parse_hero_choices_header() {
        let mut parser = LogParser::new();

        // Header line should start accumulation but not emit event
        let header = "D 13:03:17.9993121 GameState.DebugPrintEntityChoices() - id=1 Player=TestPlayer#1234 TaskList=7 ChoiceType=MULLIGAN CountMin=1 CountMax=1";
        let event = parser.parse_line(header);
        assert!(event.is_none(), "Header should not emit event");
        assert!(
            parser.pending_hero_choices.is_some(),
            "Should start accumulating"
        );
    }

    #[test]
    fn test_parse_hero_choice_entry() {
        let mut parser = LogParser::new();

        // Start with header
        let header = "D 13:03:17.9993121 GameState.DebugPrintEntityChoices() - id=1 Player=TestPlayer#1234 TaskList=7 ChoiceType=MULLIGAN CountMin=1 CountMax=1";
        parser.parse_line(header);

        // Add an entity entry
        let entry = "D 13:03:17.9993121 GameState.DebugPrintEntityChoices() -   Entities[0]=[entityName=Captain Hooktusk id=81 zone=HAND zonePos=1 cardId=TB_BaconShop_HERO_67 player=7]";
        let event = parser.parse_line(entry);
        assert!(event.is_none(), "Entry should accumulate, not emit");

        // Verify accumulated
        let choices = parser.pending_hero_choices.as_ref().unwrap();
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].name, "Captain Hooktusk");
        assert_eq!(choices[0].entity_id, 81);
        assert_eq!(choices[0].card_id, "TB_BaconShop_HERO_67");
    }

    #[test]
    fn test_parse_hero_choices_complete_sequence() {
        let mut parser = LogParser::new();

        // Header
        let header = "D 13:03:17.9993121 GameState.DebugPrintEntityChoices() - id=1 Player=TestPlayer#1234 TaskList=7 ChoiceType=MULLIGAN CountMin=1 CountMax=1";
        parser.parse_line(header);

        // Source (ignored)
        let source = "D 13:03:17.9993121 GameState.DebugPrintEntityChoices() -   Source=GameEntity";
        parser.parse_line(source);

        // Four hero entries
        let entries = [
            "D 13:03:17.9993121 GameState.DebugPrintEntityChoices() -   Entities[0]=[entityName=Captain Hooktusk id=81 zone=HAND zonePos=1 cardId=TB_BaconShop_HERO_67 player=7]",
            "D 13:03:17.9993121 GameState.DebugPrintEntityChoices() -   Entities[1]=[entityName=Sindragosa id=82 zone=HAND zonePos=2 cardId=TB_BaconShop_HERO_27 player=7]",
            "D 13:03:17.9993121 GameState.DebugPrintEntityChoices() -   Entities[2]=[entityName=Kerrigan id=84 zone=HAND zonePos=4 cardId=BG31_HERO_811 player=7]",
            "D 13:03:17.9993121 GameState.DebugPrintEntityChoices() -   Entities[3]=[entityName=Tin-o-Mechano id=83 zone=HAND zonePos=3 cardId=BG24_HERO_204 player=7]",
        ];
        for entry in entries {
            parser.parse_line(entry);
        }

        // Verify we have 4 choices accumulated
        assert_eq!(parser.pending_hero_choices.as_ref().unwrap().len(), 4);

        // End with a non-EntityChoices line to flush
        let flush_line =
            "D 13:03:18.0000000 GameState.DebugPrintPower() - TAG_CHANGE Entity=1 tag=STEP value=1";
        let event = parser.parse_line(flush_line);

        match event {
            Some(LogEvent::Player(PlayerEvent::HeroChoicesAvailable { choices })) => {
                assert_eq!(choices.len(), 4);
                assert_eq!(choices[0].name, "Captain Hooktusk");
                assert_eq!(choices[1].name, "Sindragosa");
                assert_eq!(choices[2].name, "Kerrigan");
                assert_eq!(choices[3].name, "Tin-o-Mechano");
            }
            other => panic!("Expected HeroChoicesAvailable, got {:?}", other),
        }
    }

    #[test]
    fn test_parse_hero_selected() {
        let mut parser = LogParser::new();

        let line = "D 13:03:37.0884439 GameState.SendChoices() -   m_chosenEntities[0]=[entityName=Tin-o-Mechano id=83 zone=HAND zonePos=4 cardId=BG24_HERO_204_SKIN_C player=7]";
        let event = parser.parse_line(line);

        match event {
            Some(LogEvent::Player(PlayerEvent::HeroSelected { entity_id, card_id })) => {
                assert_eq!(entity_id, 83);
                assert_eq!(card_id, "BG24_HERO_204_SKIN_C");
            }
            other => panic!("Expected HeroSelected, got {:?}", other),
        }
    }

    #[test]
    fn test_non_mulligan_choices_ignored() {
        let mut parser = LogParser::new();

        // Non-MULLIGAN choice type should not start accumulation
        let header = "D 13:03:17.9993121 GameState.DebugPrintEntityChoices() - id=1 Player=TestPlayer#1234 TaskList=7 ChoiceType=GENERAL CountMin=1 CountMax=1";
        let event = parser.parse_line(header);
        assert!(event.is_none());
        assert!(
            parser.pending_hero_choices.is_none(),
            "Should not accumulate non-MULLIGAN choices"
        );
    }

    #[test]
    fn test_send_choices_header_ignored() {
        let mut parser = LogParser::new();

        // SendChoices header line (without m_chosenEntities) should not emit
        let header = "D 13:03:37.0884439 GameState.SendChoices() - id=1 ChoiceType=MULLIGAN";
        let event = parser.parse_line(header);
        assert!(event.is_none(), "SendChoices header should not emit event");
    }
}

#[cfg(test)]
mod acc1_tests {
    use super::*;

    /// CHANGE_ENTITY replaces an entity's card id in place (trinket pickup
    /// renames the BG30_Trinket_1st/2nd placeholder; golden upgrades) and
    /// must be applied like SHOW_ENTITY.
    #[test]
    fn test_change_entity_updates_card_id_and_tags() {
        let mut parser = LogParser::new();
        let change = "D 20:16:11.6023365 GameState.DebugPrintPower() - CHANGE_ENTITY - Updating Entity=[entityName=Lesser Trinket id=321 zone=PLAY zonePos=0 cardId=BG30_Trinket_1st player=8] CardID=BG30_MagicItem_420";
        assert!(parser.parse_line(change).is_none(), "starts block");

        let tag1 = "D 20:16:11.6023365 GameState.DebugPrintPower() -     tag=CARDTYPE value=BATTLEGROUND_TRINKET";
        assert!(parser.parse_line(tag1).is_none());
        let tag2 = "D 20:16:11.6023365 GameState.DebugPrintPower() -     tag=TAG_SCRIPT_DATA_NUM_1 value=4";
        assert!(parser.parse_line(tag2).is_none());

        let event = parser
            .parse_line("D 20:16:11.6023365 GameState.DebugPrintPower() - TAG_CHANGE Entity=321 tag=ZONE value=PLAY")
            .expect("block flushed");
        match event {
            LogEvent::Entity(EntityEvent::Show {
                entity_id,
                card_id,
                tags,
            }) => {
                assert_eq!(entity_id, 321);
                assert_eq!(card_id, "BG30_MagicItem_420");
                assert!(tags.contains(&(GameTag::from_name("CARDTYPE"), 44)));
                assert!(tags.contains(&(GameTag::ScriptDataNum1, 4)));
            }
            other => panic!("Expected Show from CHANGE_ENTITY, got {other:?}"),
        }
    }

    /// Game end as Power.log really writes it: text PLAYSTATE values on
    /// the BattleTag-named player entity.
    #[test]
    fn test_playstate_text_values_parse() {
        for (word, want) in [("PLAYING", 1), ("WON", 4), ("LOST", 5), ("TIED", 6), ("CONCEDED", 8)] {
            let mut parser = LogParser::new();
            let line = format!(
                "D 18:16:02.1234567 GameState.DebugPrintPower() - TAG_CHANGE Entity=HellKaiser#2265 tag=PLAYSTATE value={word} "
            );
            match parser.parse_line(&line).expect("named PLAYSTATE change") {
                LogEvent::Entity(EntityEvent::TagChangeNamed { name, tag, value }) => {
                    assert_eq!(name, "HellKaiser#2265");
                    assert_eq!(tag, GameTag::PlayState);
                    assert_eq!(value, want, "{word}");
                }
                other => panic!("unexpected event for {word}: {other:?}"),
            }
        }
    }

    /// The DebugPrintGame battle-tag announcement must parse into a
    /// BattleTag event.
    #[test]
    fn test_battle_tag_announcement_parses() {
        let mut parser = LogParser::new();
        let line =
            "D 21:52:30.4007936 GameState.DebugPrintGame() - PlayerID=6, PlayerName=moandip#2455";
        let event = parser.parse_line(line).expect("battle tag event");
        match event {
            LogEvent::Player(PlayerEvent::BattleTag { player_id, name }) => {
                assert_eq!(player_id, 6);
                assert_eq!(name, "moandip#2455");
            }
            other => panic!("Expected BattleTag, got {other:?}"),
        }
    }

    /// Battle-tag-named TAG_CHANGE lines (the globalInfo counter updates)
    /// must parse as TagChangeNamed instead of being dropped.
    #[test]
    fn test_battle_tag_named_tag_change_parses() {
        let mut parser = LogParser::new();
        let line = "D 21:53:49.0839559 GameState.DebugPrintPower() -     TAG_CHANGE Entity=moandip#2455 tag=4212 value=8 ";
        let event = parser.parse_line(line).expect("named tag change");
        match event {
            LogEvent::Entity(EntityEvent::TagChangeNamed { name, tag, value }) => {
                assert_eq!(name, "moandip#2455");
                assert_eq!(tag, GameTag::Unknown("4212".into()));
                assert_eq!(value, 8);
            }
            other => panic!("Expected TagChangeNamed, got {other:?}"),
        }
    }

    /// Bracketed and numeric TAG_CHANGE forms keep their entity ids (no
    /// regression from the new named-entity alternative).
    #[test]
    fn test_tag_change_forms_still_resolve() {
        let mut parser = LogParser::new();
        let bracketed = "D 12:34:56.7890123 GameState.DebugPrintPower() -     TAG_CHANGE Entity=[entityName=GameEntity id=1 zone=PLAY zonePos=0 cardId= player=1] tag=STEP value=BEGIN_MULLIGAN";
        match parser.parse_line(bracketed).expect("bracketed") {
            LogEvent::Entity(EntityEvent::TagChange { entity_id, .. }) => {
                assert_eq!(entity_id, 1)
            }
            other => panic!("Expected TagChange, got {other:?}"),
        }
        let numeric = "D 12:34:56.7890123 GameState.DebugPrintPower() -     TAG_CHANGE Entity=42 tag=HEALTH value=7";
        match parser.parse_line(numeric).expect("numeric") {
            LogEvent::Entity(EntityEvent::TagChange { entity_id, .. }) => {
                assert_eq!(entity_id, 42)
            }
            other => panic!("Expected TagChange, got {other:?}"),
        }
    }
}
