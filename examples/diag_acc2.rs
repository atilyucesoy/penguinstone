//! ACC2 replay verification: does mid-combat re-simulation beat the
//! once-per-combat snapshot at predicting actual combat outcomes?
//!
//! Replays a real Power.log through the production parser → controller
//! pipeline, and for every combat where the live dispatch policy succeeds
//! (`build_battle_input` + `is_dispatch_ready`) computes TWO predictions:
//! - baseline: the once-per-combat input at CombatStarted (current tracker)
//! - rerun: the LAST mid-combat rebuild emulating the ACC2 cadence —
//!   watch-window only, debounced ("batch"): one candidate rebuild every
//!   1200 parsed events ≈ 2 s of tag stream, hard-capped at 4 per combat,
//!   dispatch-ready gate on every rebuild
//!   (WatchedCombatEnded closes the window exactly like production).
//!
//! Actual outcome from hero effective-health deltas over the combat window
//! (loser takes lethal damage); result scoring as in diag_fix4:
//! contested (45–55%) predictions commit to no side, otherwise the favored
//! side must match the actual side.
//!
//! Usage: `diag_acc2 <Power.log>`

use penguinstone::controller::{GameController, StateChange};
use penguinstone::services::log_parser::LogParser;
use penguinstone::services::sim_mapper::{
    DEFAULT_SIMS, build_battle_input, is_dispatch_ready,
};
use penguinstone::services::simulator::{SimulatorConfig, SimulatorService};
use std::io::BufRead;

/// How many parsed events approximate one `MIN_RERUN_INTERVAL` (2 s of
/// real-time tag stream; the production debounce is wall-clock, a replay is
/// offline, so the event count is the honest deterministic proxy used by
/// the diag_fix4 retry emulation as well).
const DEBOUNCE_EVENTS: u64 = 1200;
/// Same hard cap as the production controller.
const MAX_RERUNS: u32 = 4;

/// Should the prediction be scored as agreeing with the actual side?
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

struct Totals {
    scored: usize,
    baseline_hits: usize,
    rerun_hits: usize,
    improved: usize,
    ties_flipped: usize,
    misses_baseline: Vec<String>,
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: diag_acc2 <Power.log>");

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

    struct Tracked {
        turn: i32,
        opponent: i32,
        opponent_name: Option<String>,
        baseline_input: Option<serde_json::Value>,
        rerun_input: Option<serde_json::Value>,
        reruns: u32,
        events_since_check: u64,
        local_hp_at_start: Option<i32>,
        opp_hp_at_start: Option<i32>,
    }

    let mut tracking: Option<Tracked> = None;
    let mut totals = Totals {
        scored: 0,
        baseline_hits: 0,
        rerun_hits: 0,
        improved: 0,
        ties_flipped: 0,
        misses_baseline: Vec::new(),
    };
    let mut sim_failed = 0usize;

    for line in std::io::BufReader::new(file).lines() {
        let Ok(line) = line else { break };
        let Some(event) = parser.parse_line(&line) else {
            continue;
        };

        let changes = controller.process_event(event, Some(&noop));

        // Baseline snapshot at combat start — the current tracker's exact
        // dispatch time.
        for change in &changes {
            if let StateChange::CombatStarted {
                next_opponent_id: Some(opp),
                ..
            } = change
            {
                let state = controller.state();
                let baseline = build_battle_input(state, Some(*opp))
                    .map(|i| is_dispatch_ready(&i).then_some(i))
                    .ok()
                    .flatten();
                tracking = Some(Tracked {
                    turn: state.bg_turn(),
                    opponent: *opp,
                    opponent_name: state.player_by_number(*opp).map(|p| p.name.clone()),
                    baseline_input: baseline,
                    rerun_input: None,
                    reruns: 0,
                    events_since_check: 0,
                    local_hp_at_start: state.local_player().map(|p| p.effective_health()),
                    opp_hp_at_start: state.player_by_number(*opp).map(|p| p.effective_health()),
                });
            }
        }

        if let Some(t) = tracking.as_mut() {
            t.events_since_check += 1;
            // ACC2 cadence emulation: debounced batches, capped, inside the
            // watched-combat window only (WatchedCombatEnded closes it).
            if t.events_since_check >= DEBOUNCE_EVENTS
                && t.reruns < MAX_RERUNS
                && let Ok(input) = build_battle_input(controller.state(), Some(t.opponent))
                && is_dispatch_ready(&input)
            {
                t.rerun_input = Some(input);
                t.reruns += 1;
                t.events_since_check = 0;
            }
        }

        for change in changes {
            match change {
                StateChange::WatchedCombatEnded
                | StateChange::RecruitStarted
                | StateChange::GameEnded { .. } => {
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

                    let Some(baseline_input) = t.baseline_input else {
                        continue;
                    };
                    // Ground truth hygiene: an effective-health INCREASE
                    // inside a combat window means a player was re-resolved;
                    // the outcome is unavailable.
                    if local_delta > 0 || opp_delta > 0 {
                        continue;
                    }
                    let opponent_name = t
                        .opponent_name
                        .clone()
                        .unwrap_or_else(|| format!("player#{opp_num}"));
                    let Some(rerun_input) = t.rerun_input else {
                        println!(
                            "turn {:>2} vs {:<24} NO RERUN INPUT ({} batches) — baseline only",
                            t.turn, opponent_name, t.reruns,
                        );
                        continue;
                    };

                    match sim.simulate(baseline_input, DEFAULT_SIMS).await {
                        Ok(base) => match sim.simulate(rerun_input, DEFAULT_SIMS).await {
                            Ok(rerun) => {
                                let base_pct = base.won_percent;
                                let rerun_pct = rerun.won_percent;
                                println!(
                                    "turn {:>2} vs {:<24} actual {:<7} | baseline W {:>5.1}% | rerun(t{}) W {:>5.1}% | hp {:+}/{:+}",
                                    t.turn,
                                    opponent_name,
                                    actual,
                                    base_pct,
                                    t.reruns,
                                    rerun_pct,
                                    local_delta,
                                    opp_delta,
                                );
                                let baseline_miss = actual != "TIE" && !agrees(actual, base_pct);
                                let rerun_miss = actual != "TIE" && !agrees(actual, rerun_pct);
                                if actual != "TIE" {
                                    totals.scored += 1;
                                    if !baseline_miss {
                                        totals.baseline_hits += 1;
                                    }
                                    if !rerun_miss {
                                        totals.rerun_hits += 1;
                                    }
                                    if baseline_miss && !rerun_miss {
                                        totals.improved += 1;
                                    }
                                    if baseline_miss {
                                        totals.misses_baseline.push(format!(
                                            "turn {} vs {}: baseline W {:.1}% but actually {} (rerun W {:.1}%, favorites {})",
                                            t.turn,
                                            opponent_name,
                                            base_pct,
                                            actual,
                                            rerun_pct,
                                            if agrees(actual, rerun_pct) { "hit" } else { "still a miss" }
                                        ));
                                    }
                                } else {
                                    totals.ties_flipped += 1;
                                }
                            }
                            Err(err) => {
                                sim_failed += 1;
                                println!(
                                    "turn {:>2} vs {:<24} RERUN sim FAILED ({err})",
                                    t.turn, opponent_name
                                );
                            }
                        },
                        Err(err) => {
                            sim_failed += 1;
                            println!(
                                "turn {:>2} vs {:<24} baseline sim FAILED ({err})",
                                t.turn, opponent_name
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let pct = |hits, scored| {
        if scored > 0 {
            f64::from(hits as u32) / f64::from(scored as u32) * 100.0
        } else {
            0.0
        }
    };
    let anchors = (totals.baseline_hits, totals.rerun_hits, totals.scored);
    println!(
        "summary: scored {}, baseline accuracy {:.1}% ({}/{}), rerun accuracy {:.1}% ({}/{}), rerun-improved misses {}, combat ties {}, sim-failed {}",
        anchors.2,
        pct(totals.baseline_hits, totals.scored),
        anchors.0,
        anchors.2,
        pct(totals.rerun_hits, totals.scored),
        anchors.1,
        anchors.2,
        totals.improved,
        totals.ties_flipped,
        sim_failed,
    );
    for m in &totals.misses_baseline {
        println!("MISS: {m}");
    }
}
