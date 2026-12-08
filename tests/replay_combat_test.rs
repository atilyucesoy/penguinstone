//! Replay-based regression test for the "odds always T 100%" bug.
//!
//! Feeds a real Power.log slice (`power_log_battle_slice.log`, covering
//! CREATE_GAME through the fourth combat) through the production
//! LogParser → GameController pipeline, and asserts that
//! `sim_mapper::build_battle_input` produces a battle snapshot the
//! sidecar accepts: non-empty boards on both sides and plausible stats.
//!
//! Regression history: before the tag-value fix, `tag=CARDTYPE
//! value=MINION` parsed as 0, the mapper's minion filter matched nothing,
//! and every simulation saw two empty boards → 0/100/0 ties.

use penguinstone::controller::{GameController, StateChange};
use penguinstone::services::log_parser::LogParser;
use penguinstone::services::sim_mapper::build_battle_input;
use std::io::{BufRead, BufReader};

/// Path of the replay fixture inside `tests/fixtures/`.
const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/power_log_battle_slice.log"
);

/// One replay-through outcome per combat snapshot.
#[derive(Debug)]
struct CombatSnapshot {
    /// Backgrounds turn number at the snapshot.
    turn: i32,
    /// Full `BgsBattleInfo` JSON from the mapper.
    input: serde_json::Value,
}

/// Replay the fixture like the live tracker does (parser → controller) and
/// each poll point (first successful mapper attempt of a combat), return
/// every combat snapshot that the mapper accepted (mirroring the live
/// retry behavior: keep processing log lines until `build_battle_input`
/// succeeds, at most `max_events` events per combat).
fn replay_combat_snapshots(max_events: u64) -> Vec<CombatSnapshot> {
    let file = std::fs::File::open(FIXTURE).expect("fixture file must exist");
    let mut parser = LogParser::new();
    let mut controller = GameController::new(false);
    let noop: fn(&str) -> Option<String> = |_| None;

    let mut in_combat = false;
    let mut event_count = 0u64;
    let mut snapshots = Vec::new();
    for line in BufReader::new(file).lines() {
        let line = line.expect("fixture-readable");
        let Some(event) = parser.parse_line(&line) else {
            continue;
        };
        for change in controller.process_event(event, Some(&noop)) {
            match change {
                StateChange::CombatStarted { .. } => {
                    in_combat = true;
                    event_count = 0;
                }
                StateChange::RecruitStarted => in_combat = false,
                _ => {}
            }
        }
        if !in_combat {
            continue;
        }
        event_count += 1;
        if !matches!(event_count, 600 | 1800 | 4000) && !event_count.is_multiple_of(200) {
            continue;
        }
        let state = controller.state();
        if let Ok(input) = build_battle_input(state, state.next_opponent_id()) {
            snapshots.push(CombatSnapshot {
                turn: state.bg_turn(),
                input,
            });
            in_combat = false;
        }
        // Mapper error → structural incompleteness at this poll point —,
        // the live tracker retries on a timer; here we keep processing.
        if event_count >= max_events {
            in_combat = false;
        }
    }
    snapshots
}

#[test]
fn first_combat_maps_nonempty_local_board() {
    let snapshots = replay_combat_snapshots(20_000);
    assert!(
        !snapshots.is_empty(),
        "at least one combat snapshot must map from the fixture"
    );
    let first = &snapshots[0];
    assert_eq!(first.turn, 1, "first snapshot is the first combat");
    let local = first.input["playerBoard"]["board"]
        .as_array()
        .expect("local board array");
    assert!(
        !local.is_empty(),
        "local board must be non-empty at combat 1"
    );
    let minion = &local[0];
    assert_eq!(minion["cardId"], "BG36_345", "first minion id");
    assert_eq!(minion["attack"], 3);
    assert_eq!(minion["health"], 3);
    // Schema the sidecar accepts: every minion has entity/card/stats keys.
    for m in local {
        assert!(m["entityId"].is_i64() && m["cardId"].is_string());
        assert!(m["attack"].is_i64() && m["health"].is_i64());
    }
}

#[test]
fn later_combats_map_both_boards_with_plausible_stats() {
    let snapshots = replay_combat_snapshots(20_000);
    // Combat 3+ (turn 3): opponent publicly has a 3+ minion board.
    let third = snapshots
        .iter()
        .find(|s| s.turn >= 3)
        .expect("fixture must reach combat 3 (turn 3)");
    let opp = third.input["opponentBoard"]["board"]
        .as_array()
        .expect("opponent board array");
    let local = third.input["playerBoard"]["board"]
        .as_array()
        .expect("local board array");
    assert!(!opp.is_empty(), "opponent board non-empty at turn 3");
    assert!(!local.is_empty(), "local board non-empty at turn 3");

    // Plausible stats: at least one attacking minion per side and no totally
    // dead board (all-zero stats would produce the 100%-tie symptom).
    let all_stats_sum = |m: &[serde_json::Value]| {
        m.iter()
            .map(|m| m["attack"].as_i64().unwrap_or(0) + m["health"].as_i64().unwrap_or(0))
            .sum::<i64>()
    };
    assert!(all_stats_sum(opp) > 0, "opponent stats must be nonzero");
    assert!(all_stats_sum(local) > 0, "local stats must be nonzero");

    // Hero info the sidecar needs.
    assert!(
        third.input["opponentBoard"]["player"]["hpLeft"]
            .as_i64()
            .expect("opponent hpLeft")
            > 0
    );
    assert!(
        third.input["playerBoard"]["player"]["cardId"]
            .as_str()
            .expect("local hero cardId")
            .contains("HERO"),
    );
    assert!(
        third.input["opponentBoard"]["player"]["cardId"]
            .as_str()
            .expect("opponent hero cardId")
            .contains("HERO"),
    );
}
