//! Diagnostic replay: feed a real Power.log through LogParser → GameController
//! up to the first (non-catchup) CombatStarted, emulate the retry schedule by
//! re-attempting the mapper, and dump the first successful sim-mapper output.

use penguinstone::controller::{GameController, StateChange};
use penguinstone::services::log_parser::LogParser;
use penguinstone::services::sim_mapper::build_battle_input;
use std::io::{BufRead, BufReader};

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: diag_replay <Power.log>");
    let file = std::fs::File::open(&path).expect("open log");
    let mut parser = LogParser::new();
    let mut controller = GameController::new(false);
    let noop: fn(&str) -> Option<String> = |_| None;

    let mut line_no = 0u64;
    let mut in_combat = false;
    let mut event_count = 0u64;
    let mut combats_done = 0u32;
    for line in BufReader::new(file).lines() {
        let line = line.expect("read line");
        line_no += 1;
        let Some(event) = parser.parse_line(&line) else {
            continue;
        };
        for change in controller.process_event(event, Some(&noop)) {
            if matches!(change, StateChange::CombatStarted { .. }) {
                in_combat = true;
                event_count = 0;
            }
            if matches!(change, StateChange::RecruitStarted) {
                in_combat = false;
            }
        }
        if !in_combat {
            continue;
        }
        event_count += 1;
        // "Timer checkpoints" for the ~first 4 s of combat (retry cadence),
        // then a lazy poll every 200 events.
        let poll = matches!(event_count, 600 | 1800 | 4000) || event_count.is_multiple_of(200);
        if poll {
            let state = controller.state();
            if let Ok(json) = build_battle_input(state, state.next_opponent_id()) {
                combats_done += 1;
                print!(
                    "[combat {} at line {line_no}, event {event_count}] ",
                    combats_done
                );
                dump(&json);
                if combats_done >= 15 {
                    break;
                }
                in_combat = false;
            }
        }
    }
}

fn dump(json: &serde_json::Value) {
    for (side, board) in [
        ("local", &json["playerBoard"]),
        ("opponent", &json["opponentBoard"]),
    ] {
        let player = &board["player"];
        println!(
            "{side}: hero={} hp={} tier={} board={} minions",
            player["cardId"],
            player["hpLeft"],
            player["tavernTier"],
            board["board"].as_array().map(|a| a.len()).unwrap_or(0),
        );
        for m in board["board"].as_array().unwrap_or(&vec![]) {
            println!(
                "    {} id={} atk={} hp={} taunt={} ds={} poison={} reborn={}",
                m["cardId"],
                m["entityId"],
                m["attack"],
                m["health"],
                m["taunt"],
                m["divineShield"],
                m["poisonous"],
                m["reborn"],
            );
        }
        if let Some(trinkets) = player["trinkets"].as_array() {
            println!("    trinkets: {trinkets:?}");
        }
        if let Some(global) = player["globalInfo"].as_object() {
            println!("    globalInfo: {global:?}");
        }
    }
    println!("turn: {}", json["gameState"]["currentTurn"]);
}

#[cfg(test)]
mod invoke {}
