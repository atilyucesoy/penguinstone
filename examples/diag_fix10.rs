//! FIX10 diagnostic: attach-enchantment stat audit on real combats.
//!
//! Replays a Power.log through the production parser → controller pipeline
//! and, at every combat phase start where the live dispatch policy succeeds,
//! compares for each mapped minion its own entity ATK/HEALTH tags against the
//! stats carried by its attached enchantment entities (CARDTYPE ENCHANTMENT,
//! ATTACHED = minion entity id).
//!
//! Usage: diag_fix10 <Power.log>

use penguinstone::controller::{GameController, StateChange};
use penguinstone::core::entity::EntityManager;
use penguinstone::core::game_tag::GameTag;
use penguinstone::services::log_parser::LogParser;
use penguinstone::services::sim_mapper::{build_battle_input, is_dispatch_ready};
use std::io::BufRead;

const ENCHANTMENT: i32 = 6;

/// (summed enchant ATK, summed enchant HEALTH, number of attached
/// enchantments) over every enchantment entity in the parsed state whose
/// ATTACHED tag points at `minion`.
fn enchant_stats(entities: &EntityManager, minion: i32) -> (i32, i32, usize) {
    let mut atk = 0;
    let mut hp = 0;
    let mut count = 0usize;
    let attached_tag = GameTag::Attached;
    for e in entities.iter() {
        if e.get_tag(GameTag::CardId) == Some(ENCHANTMENT)
            && e.get_tag(attached_tag.clone()) == Some(minion)
        {
            count += 1;
            atk += e.get_tag(GameTag::Atk).unwrap_or(0);
            hp += e.get_tag(GameTag::Health).unwrap_or(0);
        }
    }
    (atk, hp, count)
}

fn audit_board(entities: &EntityManager, board: &serde_json::Value, side: &str) {
    if let Some(minions) = board.as_array() {
        for m in minions {
            let Some(id) = m.get("entityId").and_then(|v| v.as_i64()).map(|v| v as i32) else {
                continue;
            };
            let card = m.get("cardId").and_then(|v| v.as_str()).unwrap_or("?");
            let atk = m.get("attack").and_then(|v| v.as_i64()).unwrap_or(0);
            let hp = m.get("health").and_then(|v| v.as_i64()).unwrap_or(0);
            let (ench_atk64, ench_hp64, n) = enchant_stats(entities, id);
            let ench_atk = i64::from(ench_atk64);
            let ench_hp = i64::from(ench_hp64);
            let marker = if n > 0 { "*" } else { " " };
            let gap = if n > 0 && (ench_atk != atk || ench_hp != hp) {
                format!("   <-- GAP: entity {atk}/{hp} vs ench {ench_atk}/{ench_hp}")
            } else {
                String::new()
            };
            println!(
                " {marker} {side} id {id} {card} entity {atk}/{hp} | attached(n={n}) {ench_atk}/{ench_hp}{gap}"
            );
        }
    }
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: diag_fix10 <Power.log>");
    let file = std::fs::File::open(&path).expect("open Power.log");
    let mut parser = LogParser::new();
    let mut controller = GameController::new(false);
    let noop: fn(&str) -> Option<String> = |_| None;
    let mut combat = 0i32;

    for line in std::io::BufReader::new(file).lines() {
        let Ok(line) = line else { break };
        let Some(event) = parser.parse_line(&line) else {
            continue;
        };
        for change in controller.process_event(event, Some(&noop)) {
            if let StateChange::CombatStarted {
                next_opponent_id, ..
            } = change
            {
                let state = controller.state();
                let turn = state.bg_turn();
                let Some(opp) = next_opponent_id else {
                    continue;
                };
                let Ok(input) = build_battle_input(state, Some(opp)) else {
                    continue;
                };
                if !is_dispatch_ready(&input) {
                    continue;
                }
                combat += 1;
                println!("=== combat #{combat} turn {turn} vs player#{opp}");
                audit_board(state.entities(), &input["playerBoard"]["board"], "local");
                audit_board(state.entities(), &input["opponentBoard"]["board"], "opp  ");
            }
        }
    }
}
