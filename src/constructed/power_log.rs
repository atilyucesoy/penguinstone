//! Incremental `Power.log` tokenizer for Constructed (Standard / Wild / Arena).
//!
//! Ported from Cairn's `power_log.py` (MIT). Reads only the authoritative
//! `GameState.DebugPrintPower` and `GameState.DebugPrintGame` channels (ignoring
//! `PowerTaskList`, which duplicates events for client animations).

use std::collections::HashMap;
use std::path::Path;

use lazy_static::lazy_static;
use regex::Regex;

/// Modes that do not use a Constructed deck (matched by prefix).
pub const DECKLESS_MODE_PREFIXES: [&str; 2] = ["GT_BATTLEGROUNDS", "GT_MERCENARIES"];

lazy_static! {
    static ref LINE_RE: Regex = Regex::new(
        r"^[DIWE]\s+(?P<ts>[\d:.]+)\s+GameState\.(?:DebugPrint(?P<chan>Power|Game|EntityChoices)|(?P<send>SendChoices))\(\)\s*-(?P<body>.*)$"
    )
    .expect("valid Power.log line regex");

    static ref MULLIGAN_CHOICE_HDR_RE: Regex = Regex::new(
        r"Player=(?P<player>.+?)\s+TaskList=.*ChoiceType=MULLIGAN\b"
    )
    .expect("valid mulligan choice header regex");

    static ref CHOICE_ENTITY_RE: Regex = Regex::new(
        r"^Entities\[\d+\]=\[.*\bid=(?P<id>\d+)\b.*\bplayer=(?P<player>\d+)\b"
    )
    .expect("valid choice entity regex");

    static ref ENTITY_BLOCK_RE: Regex = Regex::new(
        r"\[entityName=(?P<name>.*?)\s+id=(?P<id>\d+)\s+zone=(?P<zone>\w*)\s+zonePos=(?P<zone_pos>-?\d+)\s+cardId=(?P<card_id>\S*)\s+player=(?P<player>\d+)\]"
    )
    .expect("valid entity block regex");

    static ref TAG_CHANGE_RE: Regex =
        Regex::new(r"^TAG_CHANGE\s+Entity=(?P<ref>.+?)\s+tag=(?P<tag>\S+)\s+value=(?P<value>\S+)")
            .expect("valid TAG_CHANGE regex");

    static ref FULL_ENTITY_RE: Regex =
        Regex::new(r"^FULL_ENTITY\s+-\s+Creating\s+ID=(?P<id>\d+)\s+CardID=(?P<card_id>\S*)$")
            .expect("valid FULL_ENTITY regex");

    static ref SHOW_ENTITY_RE: Regex =
        Regex::new(r"^SHOW_ENTITY\s+-\s+Updating\s+Entity=(?P<ref>.+?)\s+CardID=(?P<card_id>\S*)$")
            .expect("valid SHOW_ENTITY regex");

    static ref CHANGE_ENTITY_RE: Regex =
        Regex::new(r"^CHANGE_ENTITY\s+-\s+Updating\s+Entity=(?P<ref>.+?)\s+CardID=(?P<card_id>\S*)$")
            .expect("valid CHANGE_ENTITY regex");

    static ref HIDE_ENTITY_RE: Regex =
        Regex::new(r"^HIDE_ENTITY\s+-\s+Entity=(?P<ref>.+?)\s+tag=(?P<tag>\S+)\s+value=(?P<value>\S+)")
            .expect("valid HIDE_ENTITY regex");

    static ref TAG_LINE_RE: Regex =
        Regex::new(r"^tag=(?P<tag>\S+)\s+value=(?P<value>\S+)\s*$").expect("valid tag line regex");

    static ref GAME_ENTITY_RE: Regex =
        Regex::new(r"^GameEntity\s+EntityID=(?P<id>\d+)$").expect("valid GameEntity regex");

    static ref PLAYER_ENTITY_RE: Regex = Regex::new(
        r"^Player\s+EntityID=(?P<id>\d+)\s+PlayerID=(?P<player_id>\d+)(?:\s+GameAccountId=\[hi=\d+\s+lo=(?P<account>\d+)\])?"
    )
    .expect("valid Player regex");

    static ref BLOCK_START_RE: Regex =
        Regex::new(r"^BLOCK_START\s+BlockType=(?P<block_type>\S+)\s+Entity=(?P<ref>.*?)(?:\s+EffectCardId=|$)")
            .expect("valid BLOCK_START regex");

    static ref SHUFFLE_RE: Regex =
        Regex::new(r"^SHUFFLE_DECK\s+PlayerID=(?P<player_id>\d+)$").expect("valid SHUFFLE_DECK regex");

    static ref GAME_INFO_RE: Regex =
        Regex::new(r"^(?P<key>GameType|FormatType)=(?P<value>\S+)$").expect("valid GameInfo regex");

    static ref PLAYER_NAME_RE: Regex =
        Regex::new(r"^PlayerID=(?P<player_id>\d+),\s*PlayerName=(?P<name>.+)$")
            .expect("valid PlayerName regex");
}

/// Entity reference parsed from a `Power.log` line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntityRef {
    pub entity_id: Option<i32>,
    pub name: Option<String>,
    pub is_game: bool,
    pub card_id: Option<String>,
    pub player: Option<i32>,
}

/// Parse an entity reference (`GameEntity`, `42`, `[entityName=... id=...]`, or BattleTag).
#[must_use]
pub fn parse_entity_ref(raw: &str) -> EntityRef {
    let trimmed = raw.trim();
    if trimmed == "GameEntity" {
        return EntityRef {
            is_game: true,
            ..Default::default()
        };
    }
    if let Ok(id) = trimmed.parse::<i32>() {
        return EntityRef {
            entity_id: Some(id),
            ..Default::default()
        };
    }
    if let Some(caps) = ENTITY_BLOCK_RE.captures(trimmed) {
        let name = caps.name("name").map(|m| m.as_str()).filter(|s| !s.is_empty());
        let card_id = caps
            .name("card_id")
            .map(|m| m.as_str())
            .filter(|s| !s.is_empty());
        return EntityRef {
            entity_id: caps.name("id").and_then(|m| m.as_str().parse().ok()),
            name: name.map(String::from),
            is_game: false,
            card_id: card_id.map(String::from),
            player: caps.name("player").and_then(|m| m.as_str().parse().ok()),
        };
    }
    EntityRef {
        name: Some(trimmed.to_string()),
        ..Default::default()
    }
}

/// Kind of entity block (`GameEntity`, `Player`, `FULL_ENTITY`, `SHOW_ENTITY`, `CHANGE_ENTITY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityDefKind {
    Game,
    Player,
    Full,
    Show,
    Change,
}

/// Entity creation or revelation block together with its immediately following `tag= value=` lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityDef {
    pub kind: EntityDefKind,
    pub entity_id: Option<i32>,
    pub card_id: Option<String>,
    pub player_id: Option<i32>,
    /// Stable `lo` part of `GameAccountId` (used for spectator detection).
    pub account_lo: Option<String>,
    pub entity_ref: Option<EntityRef>,
    pub tags: HashMap<String, String>,
}

/// Typed `Power.log` events consumed by [`crate::constructed::state::ConstructedEngine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PowerEvent {
    CreateGame {
        ts: String,
    },
    EntityDef(EntityDef),
    TagChange {
        entity_ref: EntityRef,
        tag: String,
        value: String,
        ts: String,
    },
    BlockStart {
        block_type: String,
        entity_ref: EntityRef,
    },
    BlockEnd,
    ShuffleDeck {
        player_id: i32,
    },
    GameInfo {
        key: String,
        value: String,
    },
    PlayerName {
        player_id: i32,
        name: String,
    },
    /// Ordered mulligan choice cards offered to a player (`ChoiceType=MULLIGAN`).
    MulliganChoice {
        player_name: String,
        player_id: Option<i32>,
        entity_ids: Vec<i32>,
    },
    /// Local client submitted their mulligan choice (`GameState.SendChoices() - ... ChoiceType=MULLIGAN`).
    MulliganSubmitted,
}

#[derive(Debug, Default)]
struct PendingMulliganChoice {
    player_name: String,
    player_id: Option<i32>,
    entity_ids: Vec<i32>,
}

/// Line-by-line incremental tokenizer for `Power.log`.
#[derive(Debug, Default)]
pub struct PowerLogParser {
    pending: Option<EntityDef>,
    pending_mulligan: Option<PendingMulliganChoice>,
    /// True while traversing a non-Constructed mode (Battlegrounds / Mercenaries).
    skip_deckless: bool,
}

impl PowerLogParser {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed a single raw `Power.log` line; returns 0–2 events (flushing any pending `EntityDef`).
    pub fn feed(&mut self, raw_line: &str) -> Vec<PowerEvent> {
        let Some(caps) = LINE_RE.captures(raw_line) else {
            return Vec::new();
        };
        let ts = caps["ts"].to_string();
        let body = caps["body"].trim();

        if caps.name("send").is_some() {
            let mut out = self.flush_all_pending();
            if !self.skip_deckless && body.contains("ChoiceType=MULLIGAN") {
                out.push(PowerEvent::MulliganSubmitted);
            }
            return out;
        }

        let chan = caps.name("chan").map(|m| m.as_str()).unwrap_or("");

        if chan == "EntityChoices" {
            if self.skip_deckless {
                return Vec::new();
            }
            if let Some(mhdr) = MULLIGAN_CHOICE_HDR_RE.captures(body) {
                let out = self.flush_all_pending();
                self.pending_mulligan = Some(PendingMulliganChoice {
                    player_name: mhdr["player"].trim().to_string(),
                    player_id: None,
                    entity_ids: Vec::new(),
                });
                return out;
            }
            if let Some(ref mut pm) = self.pending_mulligan {
                if let Some(ec) = CHOICE_ENTITY_RE.captures(body) {
                    if let Ok(eid) = ec["id"].parse::<i32>() {
                        pm.entity_ids.push(eid);
                    }
                    if pm.player_id.is_none() {
                        pm.player_id = ec["player"].parse::<i32>().ok();
                    }
                    // Emit cumulatively so the final Entities[N] line updates state
                    // immediately without waiting for a later GameState line.
                    return vec![PowerEvent::MulliganChoice {
                        player_name: pm.player_name.clone(),
                        player_id: pm.player_id,
                        entity_ids: pm.entity_ids.clone(),
                    }];
                }
                if body.starts_with("Source=") {
                    return Vec::new();
                }
                // Another non-mulligan choice header started; clear our mulligan block.
                self.pending_mulligan = None;
                return Vec::new();
            }
            return Vec::new();
        }

        if chan == "Game" {
            let mut out = self.flush_all_pending();
            if let Some(gi) = GAME_INFO_RE.captures(body) {
                let key = gi["key"].to_string();
                let value = gi["value"].to_string();
                if key == "GameType" {
                    self.skip_deckless = DECKLESS_MODE_PREFIXES
                        .iter()
                        .any(|p| value.starts_with(p));
                }
                out.push(PowerEvent::GameInfo { key, value });
            } else if let Some(pn) = PLAYER_NAME_RE.captures(body) {
                if let Ok(pid) = pn["player_id"].parse::<i32>() {
                    out.push(PowerEvent::PlayerName {
                        player_id: pid,
                        name: pn["name"].trim().to_string(),
                    });
                }
            }
            return out;
        }

        // Power channel
        if body == "CREATE_GAME" {
            self.skip_deckless = false;
            let mut out = self.flush_all_pending();
            out.push(PowerEvent::CreateGame { ts });
            return out;
        }

        if self.skip_deckless {
            return Vec::new();
        }

        // Indented tag= value= lines belong to the open EntityDef
        if let Some(ref mut pending) = self.pending {
            if let Some(tc) = TAG_LINE_RE.captures(body) {
                pending
                    .tags
                    .insert(tc["tag"].to_string(), tc["value"].to_string());
                return Vec::new();
            }
        }

        let mut out = self.flush_all_pending();

        if let Some(ge) = GAME_ENTITY_RE.captures(body) {
            self.pending = Some(EntityDef {
                kind: EntityDefKind::Game,
                entity_id: ge["id"].parse().ok(),
                card_id: None,
                player_id: None,
                account_lo: None,
                entity_ref: None,
                tags: HashMap::new(),
            });
        } else if let Some(pe) = PLAYER_ENTITY_RE.captures(body) {
            self.pending = Some(EntityDef {
                kind: EntityDefKind::Player,
                entity_id: pe["id"].parse().ok(),
                card_id: None,
                player_id: pe["player_id"].parse().ok(),
                account_lo: pe.name("account").map(|m| m.as_str().to_string()),
                entity_ref: None,
                tags: HashMap::new(),
            });
        } else if let Some(fe) = FULL_ENTITY_RE.captures(body) {
            let cid = fe["card_id"].trim();
            self.pending = Some(EntityDef {
                kind: EntityDefKind::Full,
                entity_id: fe["id"].parse().ok(),
                card_id: (!cid.is_empty()).then(|| cid.to_string()),
                player_id: None,
                account_lo: None,
                entity_ref: None,
                tags: HashMap::new(),
            });
        } else if let Some(se) = SHOW_ENTITY_RE.captures(body) {
            let eref = parse_entity_ref(&se["ref"]);
            let cid = se["card_id"].trim();
            self.pending = Some(EntityDef {
                kind: EntityDefKind::Show,
                entity_id: eref.entity_id,
                card_id: (!cid.is_empty()).then(|| cid.to_string()),
                player_id: None,
                account_lo: None,
                entity_ref: Some(eref),
                tags: HashMap::new(),
            });
        } else if let Some(ce) = CHANGE_ENTITY_RE.captures(body) {
            let eref = parse_entity_ref(&ce["ref"]);
            let cid = ce["card_id"].trim();
            self.pending = Some(EntityDef {
                kind: EntityDefKind::Change,
                entity_id: eref.entity_id,
                card_id: (!cid.is_empty()).then(|| cid.to_string()),
                player_id: None,
                account_lo: None,
                entity_ref: Some(eref),
                tags: HashMap::new(),
            });
        } else if let Some(he) = HIDE_ENTITY_RE.captures(body) {
            out.push(PowerEvent::TagChange {
                entity_ref: parse_entity_ref(&he["ref"]),
                tag: he["tag"].to_string(),
                value: he["value"].to_string(),
                ts,
            });
        } else if let Some(tc) = TAG_CHANGE_RE.captures(body) {
            out.push(PowerEvent::TagChange {
                entity_ref: parse_entity_ref(&tc["ref"]),
                tag: tc["tag"].to_string(),
                value: tc["value"].to_string(),
                ts,
            });
        } else if let Some(bs) = BLOCK_START_RE.captures(body) {
            out.push(PowerEvent::BlockStart {
                block_type: bs["block_type"].to_string(),
                entity_ref: parse_entity_ref(&bs["ref"]),
            });
        } else if body == "BLOCK_END" {
            out.push(PowerEvent::BlockEnd);
        } else if let Some(sh) = SHUFFLE_RE.captures(body) {
            if let Ok(pid) = sh["player_id"].parse::<i32>() {
                out.push(PowerEvent::ShuffleDeck { player_id: pid });
            }
        }

        out
    }

    /// Flush any open `EntityDef` or `MulliganChoice` at EOF or end of batch.
    pub fn flush(&mut self) -> Vec<PowerEvent> {
        self.flush_all_pending()
    }

    fn flush_all_pending(&mut self) -> Vec<PowerEvent> {
        let mut out = self.flush_pending();
        out.extend(self.flush_mulligan_pending());
        out
    }

    fn flush_mulligan_pending(&mut self) -> Vec<PowerEvent> {
        self.pending_mulligan = None;
        Vec::new()
    }

    fn flush_pending(&mut self) -> Vec<PowerEvent> {
        self.pending
            .take()
            .map(|ed| vec![PowerEvent::EntityDef(ed)])
            .unwrap_or_default()
    }
}

/// Parse an entire `Power.log` file into [`PowerEvent`]s (used by replay tests).
pub fn parse_file(path: &Path) -> std::io::Result<Vec<PowerEvent>> {
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut parser = PowerLogParser::new();
    let mut events = Vec::new();
    for line in text.lines() {
        events.extend(parser.feed(line));
    }
    events.extend(parser.flush());
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_entity_block_and_game_info() {
        let mut p = PowerLogParser::new();
        let evs = p.feed("D 00:08:05.1088643 GameState.DebugPrintPower() - CREATE_GAME");
        assert!(matches!(evs.as_slice(), [PowerEvent::CreateGame { .. }]));

        let evs = p.feed("D 00:08:05.2000000 GameState.DebugPrintGame() - GameType=GT_RANKED");
        assert!(matches!(
            evs.as_slice(),
            [PowerEvent::GameInfo { key, value }] if key == "GameType" && value == "GT_RANKED"
        ));

        let r = parse_entity_ref(
            "[entityName=Garrosh id=54 zone=PLAY zonePos=0 cardId=HERO_01b player=1]",
        );
        assert_eq!(r.entity_id, Some(54));
        assert_eq!(r.card_id.as_deref(), Some("HERO_01b"));
        assert_eq!(r.player, Some(1));
    }
}
