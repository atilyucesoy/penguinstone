// Scratch diagnostic for FIX3: emulate live line-cadence snapshot semantics.
// Usage: diag_fix3 <Power.log> [stopLine]
// Processes lines; at each catchup-free CombatStarted notes the opponent, then
// at the exact stop line (Power.log line number) snapshots the mapper input.

use penguinstone::controller::{GameController, StateChange};
use penguinstone::services::log_parser::LogParser;
use penguinstone::services::sim_mapper::build_battle_input;
use std::io::{BufRead, BufReader};

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: diag_fix3 <Power.log> [stopLine]");
    let stop_line: u64 = std::env::args()
        .nth(2)
        .map(|s| s.parse().expect("stop line"))
        .unwrap_or(u64::MAX);
    let file = std::fs::File::open(&path).expect("open log");
    let mut parser = LogParser::new();
    let mut controller = GameController::new(false);
    let noop: fn(&str) -> Option<String> = |_| None;

    let mut line_no = 0u64;
    let mut combat: Option<i32> = None;
    let mut last_c: Option<i32> = None; // next opponent player number
    for line in BufReader::new(file).lines() {
        let line = line.expect("read line");
        line_no += 1;
        if line_no >= stop_line {
            let Some(opp) = combat else {
                println!("[line {line_no}] no combat started yet");
                break;
            };
            println!("=== SNAPSHOT at line {line_no} (opp {opp}) ===");
            match build_battle_input(controller.state(), Some(opp)) {
                Ok(json) => {
                    std::fs::write(
                        "/tmp/sim_input.json",
                        serde_json::to_string_pretty(&json).unwrap(),
                    )
                    .ok();
                    dump(&json)
                }
                Err(e) => println!("mapper error: {e}"),
            }
            let st = controller.state();
            if let Some(lp) = st.local_player() {
                println!(
                    "LOCAL: entity_id={} hero_entity={:?} controller(hero)={:?}",
                    lp.entity_id,
                    lp.hero_entity_id,
                    lp.hero_entity_id
                        .and_then(|id| st.entities().get(id))
                        .and_then(|e| e.controller())
                );
                use penguinstone::core::game_tag::GameTag;
                let mut counts = std::collections::BTreeMap::new();
                for e in st.entities().iter() {
                    if e.zone() == Some(1) {
                        *counts.entry(e.controller().unwrap_or(-1)).or_insert(0) += 1;
                    }
                }
                println!("PLAY minion counts by controller: {counts:?}");
                for e in st.entities().iter() {
                    if e.zone() == Some(1) && e.get_tag(GameTag::CardId) == Some(4) {
                        println!(
                            "  PLAY minion id={} card={} ctrl={:?} pos={:?} atk={} hp={:?}",
                            e.id(),
                            e.card_id().unwrap_or("?"),
                            e.controller(),
                            e.get_tag(GameTag::ZonePosition),
                            e.attack(),
                            e.get_tag(GameTag::Health).unwrap_or(0)
                        );
                    }
                }
            }
            break;
        }
        let Some(event) = parser.parse_line(&line) else {
            continue;
        };
        if let Some(he) = controller.state().entities().get(98) {
            let c = he.controller();
            if c != last_c {
                println!("[line {line_no}] entity 98 CONTROLLER now {c:?}");
                last_c = c;
            }
        }
        for change in controller.process_event(event, Some(&noop)) {
            if let StateChange::CombatStarted {
                next_opponent_id: Some(opp),
                ..
            } = change
            {
                combat = Some(opp);
                let _ = build_battle_input(controller.state(), Some(opp))
                    .map_err(|e| println!("[line {line_no}] initial snapshot err: {e}"));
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
                "    {} id={} atk={} hp={}",
                m["cardId"], m["entityId"], m["attack"], m["health"],
            );
        }
    }
    println!("turn: {}", json["gameState"]["currentTurn"]);
}
