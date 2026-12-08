//! FIX4 replay verification: predicted odds vs ACTUAL combat outcomes.
//!
//! Replays a real Power.log through the production parser → controller
//! pipeline and, for every combat where the live-tracker dispatch policy
//! (`build_battle_input` + `is_dispatch_ready`) succeeds, compares the
//! predicted W/T/L (real sidecar, requires node + card DB) against the
//! ACTUAL outcome read from hero health deltas.
//!
//! Outcome extraction: Battlegrounds applies end-of-combat damage to the
//! loser's hero, so the hero effective-health delta between CombatStarted
//! and the next RecruitStarted tells the result:
//! - local dropped, opponent held  → the local player LOST
//! - opponent dropped, local held  → the local player WON
//! - both held                     → TIE
//!
//! Usage: `diag_fix4 <Power.log>` — prints one summary line per dispatched
//! combat plus the session's prediction hit rate.

use penguinstone::controller::{GameController, StateChange};
use penguinstone::services::log_parser::LogParser;
use penguinstone::services::sim_mapper::{
    DEFAULT_SIMS, build_battle_input, is_dispatch_ready,
};
use penguinstone::services::simulator::{SimulatorConfig, SimulatorService};
use std::io::BufRead;

/// Should the prediction be scored as agreeing with the actual side?
///
/// - Contested predictions (win 45–55%) commit to no side → not a miss.
/// - Otherwise the favored side must match the actual side.
#[must_use]
fn agrees(actual: &str, predicted_win_percent: f64) -> bool {
    if (45.0..=55.0).contains(&predicted_win_percent) {
        true
    } else if predicted_win_percent > 55.0 {
        actual == "WON"
    } else {
        actual == "LOST"
    }
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: diag_fix4 <Power.log>");

    let file = std::fs::File::open(&path).expect("open Power.log");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    runtime.block_on(run(file));
}

async fn run(file: std::fs::File) {
    let mut parser = LogParser::new();
    let mut controller = GameController::new(false);
    let noop: fn(&str) -> Option<String> = |_| None;

    let mut sim = SimulatorService::new(SimulatorConfig {
        sidecar_dir: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sidecar"),
        ..Default::default()
    });

    // Combat under observation: from CombatStarted until RecruitStarted.
    struct Tracked {
        turn: i32,
        opponent: i32,
        opponent_name: Option<String>,
        input: Option<serde_json::Value>,
        local_hp_at_start: Option<i32>,
        opp_hp_at_start: Option<i32>,
        events_since_combat_start: u64,
    }

    let mut tracking: Option<Tracked> = None;
    let mut reported = 0usize;
    let mut sim_failed = 0usize;
    let mut scored = 0usize;
    let mut hits = 0usize;
    let mut misses: Vec<String> = Vec::new();

    for line in std::io::BufReader::new(file).lines() {
        let Ok(line) = line else { break };
        let Some(event) = parser.parse_line(&line) else {
            continue;
        };

        // Live cadence mirror: while a combat window is open, retry the
        // snapshot build at the coarse event checkpoints the live tracker
        // used pre-fix (see replay_combat_test.rs).
        if let Some(t) = tracking.as_mut() {
            t.events_since_combat_start += 1;
            if t.input.is_none() && matches!(t.events_since_combat_start, 600 | 1800 | 4000) {
                let opp = t.opponent;
                if let Ok(input) = build_battle_input(controller.state(), Some(opp))
                    && is_dispatch_ready(&input)
                {
                    t.input = Some(input);
                }
            }
        }

        for change in controller.process_event(event, Some(&noop)) {
            match change {
                StateChange::CombatStarted {
                    next_opponent_id, ..
                } => {
                    let Some(opp) = next_opponent_id else {
                        continue;
                    };
                    let state = controller.state();
                    let input = build_battle_input(state, Some(opp))
                        .map(|i| is_dispatch_ready(&i).then_some(i))
                        .ok() // structural mapper error → the live retry path
                        .flatten();
                    let opponent_name = state.player_by_number(opp).map(|p| p.name.clone());
                    tracking = Some(Tracked {
                        turn: state.bg_turn(),
                        opponent: opp,
                        opponent_name,
                        input,
                        local_hp_at_start: state.local_player().map(|p| p.effective_health()),
                        opp_hp_at_start: state.player_by_number(opp).map(|p| p.effective_health()),
                        events_since_combat_start: 0,
                    });
                }
                StateChange::RecruitStarted | StateChange::GameEnded { .. } => {
                    let Some(t) = tracking.take() else { continue };
                    let opp_num = t.opponent;

                    // Actual outcome from hero effective-health deltas.
                    let local_delta = controller
                        .state()
                        .local_player()
                        .map(|p| p.effective_health())
                        .unwrap_or_default()
                        - t.local_hp_at_start.unwrap_or_default();
                    let opp_delta = controller
                        .state()
                        .player_by_number(opp_num)
                        .map(|p| p.effective_health())
                        .unwrap_or_default()
                        - t.opp_hp_at_start.unwrap_or_default();
                    let actual = if opp_delta < 0 {
                        "WON"
                    } else if local_delta < 0 {
                        "LOST"
                    } else {
                        "TIE"
                    };

                    let Some(input) = t.input else { continue }; // never dispatched

                    // Ground-truth hygiene: an effective-health INCREASE inside
                    // a combat window means a player was re-resolved (game
                    // restart / hero exchange) — outcome is unavailable.
                    if local_delta > 0 || opp_delta > 0 {
                        continue;
                    }

                    let opponent_name = t
                        .opponent_name
                        .clone()
                        .unwrap_or_else(|| format!("player#{opp_num}"));
                    match sim.simulate(input, DEFAULT_SIMS).await {
                        Ok(outcome) => {
                            reported += 1;
                            println!(
                                "turn {:>2} vs {:<24} predicted: W {:>5.1}% / T {:>5.1}% / L {:>5.1}%  actual: {:<7}  (local hp {:+}, opp hp {:+})",
                                t.turn,
                                opponent_name,
                                outcome.won_percent,
                                outcome.tied_percent,
                                outcome.lost_percent,
                                actual,
                                local_delta,
                                opp_delta,
                            );
                            if actual != "TIE" {
                                scored += 1;
                                if agrees(actual, outcome.won_percent) {
                                    hits += 1;
                                } else {
                                    misses.push(format!(
                                        "turn {} vs {}: predicted W {:.1}% but actually {}",
                                        t.turn, opponent_name, outcome.won_percent, actual
                                    ));
                                }
                            }
                        }
                        Err(err) => {
                            sim_failed += 1;
                            println!(
                                "turn {:>2} vs {:<24} sim FAILED ({err}) actual: {:<7} (local hp {:+} / opp hp {:+})",
                                t.turn, opponent_name, actual, local_delta, opp_delta,
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let accuracy = if scored > 0 {
        f64::from(hits as u32) / f64::from(scored as u32) * 100.0
    } else {
        0.0
    };
    println!(
        "summary: dispatched+predicted {reported}, sim-failed {sim_failed}, scored {scored}, hits {hits}, accuracy {accuracy:.1}%"
    );
    for m in &misses {
        println!("MISS: {m}");
    }
}
