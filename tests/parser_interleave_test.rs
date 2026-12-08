//! Regression test for the catch-up pending-line starvation bug (Fix 3).
//!
//! When a multi-line FULL_ENTITY block closes on a TAG_CHANGE line, that
//! close line was queued in `pending_lines`; consuming it swallowed the
//! *current* raw line instead of re-queueing it. During catch-up (GameState
//! and PowerTaskList interleave) this displaced whole FULL_ENTITY headers —
//! in the real session the local hero's `FULL_ENTITY - Creating ID=98` was
//! dropped, so the entity never got its CONTROLLER tag and the live sim
//! mapper resolved the local controller to a stale fallback (empty local
//! board → W 0% / T 0% / L 100% on every combat).

use penguinstone::controller::GameController;
use penguinstone::core::game_tag::GameTag;
use penguinstone::services::log_parser::{EntityEvent, LogEvent, LogParser};

/// Real-log shape: entity 97's block closes on a TAG_CHANGE line (which gets
/// queued), and the very next raw line is the FULL_ENTITY header of the
/// local hero (entity 98) followed by its tag block.
const CATCHUP_BLOCK: &[&str] = &[
    // Block: player entity 97 (closes on the TAG_CHANGE line below).
    "D 15:10:44.0706621 GameState.DebugPrintPower() -     FULL_ENTITY - Creating ID=97 CardID=BG31_HERO_006",
    "D 15:10:44.0706621 GameState.DebugPrintPower() -         tag=CONTROLLER value=8",
    "D 15:10:44.0706621 GameState.DebugPrintPower() -         tag=CARDTYPE value=HERO",
    "D 15:10:44.0706621 GameState.DebugPrintPower() -         tag=4901 value=1",
    "D 15:10:44.0706621 GameState.DebugPrintPower() -     TAG_CHANGE Entity=97 tag=4901 value=0",
    // The hero block that used to be swallowed in its entirety.
    "D 15:10:44.0706621 GameState.DebugPrintPower() -     FULL_ENTITY - Creating ID=98 CardID=TB_BaconShop_HERO_44_SKIN_E",
    "D 15:10:44.0706621 GameState.DebugPrintPower() -         tag=CONTROLLER value=8",
    "D 15:10:44.0706621 GameState.DebugPrintPower() -         tag=CARDTYPE value=HERO",
    "D 15:10:44.0706621 GameState.DebugPrintPower() -         tag=ZONE value=SETASIDE",
    "D 15:10:44.0706621 GameState.DebugPrintPower() -         tag=HEALTH value=30",
    // Close of entity 98's block.
    "D 15:10:44.0706621 GameState.DebugPrintPower() -     TAG_CHANGE Entity=98 tag=ARMOR value=10",
];

type FullTags = Vec<(GameTag, i32)>;
type FullEventRecord = (i32, Option<String>, FullTags);

fn full_entities(parser: &mut LogParser) -> Vec<FullEventRecord> {
    let mut out = Vec::new();
    for line in CATCHUP_BLOCK {
        if let Some(LogEvent::Entity(EntityEvent::Full {
            entity_id,
            card_id,
            tags,
        })) = parser.parse_line(line)
        {
            out.push((entity_id, card_id, tags));
        }
    }
    out
}

#[test]
fn full_entity_header_is_not_swallowed_by_queued_lines() {
    let mut parser = LogParser::new();
    let events = full_entities(&mut parser);
    let hero = events
        .iter()
        .find(|(id, ..)| *id == 98)
        .expect("local hero FULL_ENTITY must be emitted despite queued lines");
    assert_eq!(hero.1.as_deref(), Some("TB_BaconShop_HERO_44_SKIN_E"));
    assert!(
        hero.2.contains(&(GameTag::Controller, 8)),
        "hero CONTROLLER tag must survive catch-up"
    );
}

#[test]
fn local_hero_controller_survives_to_mapper_controller_id() {
    let mut parser = LogParser::new();
    let mut controller = GameController::new(false);
    for line in CATCHUP_BLOCK {
        if let Some(event) = parser.parse_line(line) {
            let _ = controller.process_event(event, None::<&fn(&str) -> Option<String>>);
        }
    }
    let he = controller.state().entities().get(98).expect("hero entity");
    assert_eq!(
        he.card_id().map(str::to_owned),
        Some("TB_BaconShop_HERO_44_SKIN_E".to_string())
    );
    assert_eq!(he.controller(), Some(8), "CONTROLLER tag must be stored");
}
