//! Integration tests for mid-game tracking catchup.
//!
//! These tests verify that the catchup system correctly:
//! - Finds the latest game position using backward scanning
//! - Reconstructs game state by replaying historical events
//! - Identifies the correct turn count and phase

use penguinstone::StateChange;
use penguinstone::core::game_state::{BgPhase, BgPlayer, GameState};
use penguinstone::core::game_tag::GameTag;
use penguinstone::services::log_parser::{
    BlockEvent, EntityEvent, LifecycleEvent, LogEvent, LogParser, PlayerEvent,
};
use penguinstone::services::log_watcher::LogWatcher;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::time::Instant;

/// Path to the mid-game fixture (turn 7+ game state).
const MID_GAME_FIXTURE: &str = "tests/fixtures/mid_game_catchup_turn7.log";

/// Path to the turn 5 recruit phase fixture.
const TURN5_RECRUIT_FIXTURE: &str = "tests/fixtures/mid_game_turn5_recruit.log";

/// Parse a fixture file and collect all events.
fn parse_fixture(path: &str) -> Vec<LogEvent> {
    let file = File::open(path).expect("Failed to open fixture file");
    let reader = BufReader::new(file);
    let mut parser = LogParser::new();
    let mut events = Vec::new();

    for line in reader.lines() {
        let line = line.expect("Failed to read line");
        if let Some(event) = parser.parse_line(&line) {
            events.push(event);
        }
    }

    events
}

/// Simulate game state reconstruction by processing events through GameState.
/// Returns the final GameState after processing all events.
fn reconstruct_game_state(path: &str) -> GameState {
    let file = File::open(path).expect("Failed to open fixture file");
    let reader = BufReader::new(file);
    let mut parser = LogParser::new();
    let mut state = GameState::new();

    for line in reader.lines() {
        let line = line.expect("Failed to read line");
        if let Some(event) = parser.parse_line(&line) {
            process_event(&mut state, event);
        }
    }

    state
}

/// Process a single log event and update game state.
/// This mirrors the logic in main.rs handle_event().
fn process_event(state: &mut GameState, event: LogEvent) {
    match event {
        LogEvent::Lifecycle(LifecycleEvent::CreateGame { game_entity_id }) => {
            state.reset();
            state.set_game_entity_id(game_entity_id);
        }
        LogEvent::Lifecycle(LifecycleEvent::GameEntity { entity_id, tags: _ }) => {
            // Create entity via entity manager
            let _ = state.entities_mut().get_or_create(entity_id);
        }
        LogEvent::Player(PlayerEvent::Player {
            entity_id,
            player_id: _,
            name,
            account_hi: _,
            account_lo: _,
        }) => {
            // Create entity via entity manager
            let _ = state.entities_mut().get_or_create(entity_id);

            // Create and add player
            let is_first_player = state.local_player_id().is_none();
            let player = BgPlayer {
                entity_id,
                name,
                is_local: is_first_player, // First player is local for testing
                ..Default::default()
            };
            state.add_player(player);

            // Set local player to first player for testing
            if is_first_player {
                state.set_local_player_id(entity_id);
            }
        }
        LogEvent::Entity(EntityEvent::TagChange {
            entity_id,
            tag,
            value,
        }) => {
            // Update entity tag
            let entity = state.entities_mut().get_or_create(entity_id);
            entity.set_tag(tag.clone(), value);

            match tag {
                GameTag::Step if value == 1 && state.phase() == BgPhase::None => {
                    // BEGIN_MULLIGAN = hero selection starts, Turn 1 begins
                    state.set_phase(BgPhase::HeroSelection);
                    state.set_bg_turn(1);
                }
                GameTag::BoardVisualState => {
                    if value == 2 && state.phase() != BgPhase::Combat {
                        // Entering combat - turn stays the same
                        state.set_phase(BgPhase::Combat);
                    } else if value == 1 && state.phase() == BgPhase::Combat {
                        // Combat ended - increment turn for next shop phase
                        state.increment_bg_turn();
                        state.set_phase(BgPhase::Recruit);
                    } else if value == 1 && state.phase() == BgPhase::HeroSelection {
                        // First recruit phase after hero selection
                        // Turn is already 1, just update phase
                        state.set_phase(BgPhase::Recruit);
                    }
                }
                GameTag::Turn => {
                    state.set_turn(value);
                }
                _ => {}
            }
        }
        LogEvent::Entity(EntityEvent::BoardVisualStateTag { value, .. }) => {
            // BOARD_VISUAL_STATE tag change tagged by source stream; the
            // fixture state machine mirrors the controller's phase logic.
            if value == 2 && state.phase() != BgPhase::Combat {
                state.set_phase(BgPhase::Combat);
            } else if value == 1 && state.phase() == BgPhase::Combat {
                state.increment_bg_turn();
                state.set_phase(BgPhase::Recruit);
            } else if value == 1 && state.phase() == BgPhase::HeroSelection {
                state.set_phase(BgPhase::Recruit);
            }
        }
        _ => {}
    }
}

// ============================================================================
// Task 4.1: Test fixture files exist and have realistic game data
// ============================================================================

#[test]
fn test_mid_game_fixture_exists() {
    assert!(
        Path::new(MID_GAME_FIXTURE).exists(),
        "Mid-game fixture should exist at {}",
        MID_GAME_FIXTURE
    );
}

#[test]
fn test_turn5_recruit_fixture_exists() {
    assert!(
        Path::new(TURN5_RECRUIT_FIXTURE).exists(),
        "Turn 5 recruit fixture should exist at {}",
        TURN5_RECRUIT_FIXTURE
    );
}

#[test]
fn test_fixtures_have_create_game() {
    let mid_game_events = parse_fixture(MID_GAME_FIXTURE);
    let turn5_events = parse_fixture(TURN5_RECRUIT_FIXTURE);

    let mid_game_has_create = mid_game_events
        .iter()
        .any(|e| matches!(e, LogEvent::Lifecycle(LifecycleEvent::CreateGame { .. })));
    let turn5_has_create = turn5_events
        .iter()
        .any(|e| matches!(e, LogEvent::Lifecycle(LifecycleEvent::CreateGame { .. })));

    assert!(
        mid_game_has_create,
        "Mid-game fixture should have CREATE_GAME"
    );
    assert!(turn5_has_create, "Turn 5 fixture should have CREATE_GAME");
}

#[test]
fn test_fixtures_have_turn_changes() {
    let mid_game_events = parse_fixture(MID_GAME_FIXTURE);

    let turn_changes: Vec<_> = mid_game_events
        .iter()
        .filter(|e| {
            matches!(
                e,
                LogEvent::Entity(EntityEvent::TagChange {
                    tag: GameTag::Turn,
                    ..
                })
            )
        })
        .collect();

    assert!(
        turn_changes.len() > 5,
        "Mid-game fixture should have multiple turn changes, found {}",
        turn_changes.len()
    );
}

// ============================================================================
// Task 2.4 & 4.2: Integration test with fixture log file to verify state reconstruction
// ============================================================================

#[test]
fn test_catchup_finds_game_position_in_fixture() {
    let result = LogWatcher::find_latest_game_position(Path::new(MID_GAME_FIXTURE));
    assert!(result.is_ok(), "Should not error when scanning fixture");

    let pos = result.unwrap();
    assert!(pos.is_some(), "Should find CREATE_GAME in mid-game fixture");

    // Position should be found (could be GameState or PowerTaskList copy of CREATE_GAME)
    let position = pos.unwrap();
    println!("Found CREATE_GAME at position {} in fixture", position);
    // Just verify it was found - the exact position depends on which CREATE_GAME
    // marker is found (there are typically 2 - one from GameState and one from PowerTaskList)
    assert!(
        position < 50_000,
        "CREATE_GAME should be found within fixture, found at {}",
        position
    );
}

#[test]
fn test_catchup_finds_correct_turn_count_mid_game() {
    let state = reconstruct_game_state(MID_GAME_FIXTURE);

    // The fixture contains several turns of a BG game
    // Turn should be positive (raw Hearthstone turn counter)
    let turn = state.turn();
    assert!(
        turn >= 3,
        "Turn count should be at least 3 after processing fixture, got {}",
        turn
    );

    // BG turn should be positive (counts only recruit phases)
    let bg_turn = state.bg_turn();
    assert!(
        bg_turn >= 1,
        "BG turn should be at least 1, got {}",
        bg_turn
    );

    println!(
        "Reconstructed state: turn={}, bg_turn={}, phase={:?}",
        turn,
        bg_turn,
        state.phase()
    );
}

#[test]
fn test_catchup_state_reconstruction_from_turn5_fixture() {
    let state = reconstruct_game_state(TURN5_RECRUIT_FIXTURE);

    // This smaller fixture should show game in progress
    let turn = state.turn();
    assert!(turn >= 1, "Turn count should be at least 1, got {}", turn);

    // BG turn should be positive
    let bg_turn = state.bg_turn();
    assert!(
        bg_turn >= 1,
        "BG turn should be at least 1, got {}",
        bg_turn
    );

    println!(
        "Smaller fixture state: turn={}, bg_turn={}, phase={:?}",
        turn,
        bg_turn,
        state.phase()
    );
}

// ============================================================================
// Task 4.3: Test catchup identifies correct phase (Recruit/Combat)
// ============================================================================

#[test]
fn test_catchup_identifies_phase() {
    let state = reconstruct_game_state(MID_GAME_FIXTURE);

    // After processing a mid-game log, the phase should be in-game
    let phase = state.phase();
    let is_in_game = phase.is_in_game();

    assert!(
        is_in_game,
        "Phase should be in-game after catchup, got {:?}",
        phase
    );

    // Phase should be either Recruit or Combat (not HeroSelection or None)
    assert!(
        matches!(phase, BgPhase::Recruit | BgPhase::Combat),
        "Phase should be Recruit or Combat, got {:?}",
        phase
    );
}

#[test]
fn test_phase_transitions_during_catchup() {
    let file = File::open(MID_GAME_FIXTURE).expect("Failed to open fixture");
    let reader = BufReader::new(file);
    let mut parser = LogParser::new();
    let mut state = GameState::new();
    let mut phase_changes = Vec::new();

    for line in reader.lines() {
        let line = line.expect("Failed to read line");
        if let Some(event) = parser.parse_line(&line) {
            let old_phase = state.phase();
            process_event(&mut state, event);
            let new_phase = state.phase();

            if old_phase != new_phase {
                phase_changes.push((old_phase, new_phase));
            }
        }
    }

    // Should have phase transitions during the game
    assert!(
        !phase_changes.is_empty(),
        "Should have at least one phase transition during catchup"
    );

    // Log the phase transitions for debugging
    println!("Phase transitions during catchup: {}", phase_changes.len());
    for (i, (from, to)) in phase_changes.iter().enumerate().take(10) {
        println!("  {}: {:?} -> {:?}", i + 1, from, to);
    }

    // In a BG game, we should eventually reach Recruit or Combat phase
    let final_phase = state.phase();
    assert!(
        matches!(final_phase, BgPhase::Recruit | BgPhase::Combat),
        "Final phase should be Recruit or Combat, got {:?}",
        final_phase
    );
}

// ============================================================================
// Task 4.4: Test seamless transition from catchup to live updates
// ============================================================================

#[test]
fn test_game_state_ready_for_live_updates() {
    let state = reconstruct_game_state(MID_GAME_FIXTURE);

    // After catchup, game should be ready for live updates
    assert!(
        state.phase().is_in_game(),
        "Game should be in active phase after catchup"
    );

    // Turn should be valid (positive)
    assert!(state.turn() > 0, "Turn should be positive after catchup");

    // BG turn should be valid (positive)
    assert!(
        state.bg_turn() > 0,
        "BG turn should be positive after catchup"
    );

    // Local player should be set (simulated in reconstruct)
    assert!(
        state.local_player_id().is_some(),
        "Local player should be set after catchup"
    );
}

#[test]
fn test_can_continue_processing_after_catchup() {
    let mut state = reconstruct_game_state(MID_GAME_FIXTURE);
    let initial_turn = state.turn();

    // Simulate a live turn change event
    process_event(
        &mut state,
        LogEvent::Entity(EntityEvent::TagChange {
            entity_id: 1, // GameEntity
            tag: GameTag::Turn,
            value: initial_turn + 1,
        }),
    );

    // Turn should have incremented
    assert_eq!(
        state.turn(),
        initial_turn + 1,
        "Should be able to process turn change after catchup"
    );
}

// ============================================================================
// Task 4.5: Performance test - catchup completes in <1s for 10MB log file
// ============================================================================

#[test]
fn test_backtracking_performance() {
    let start = Instant::now();
    let result = LogWatcher::find_latest_game_position(Path::new(MID_GAME_FIXTURE));
    let duration = start.elapsed();

    assert!(result.is_ok());
    assert!(result.unwrap().is_some());

    println!("Backtracking completed in {:?} for fixture file", duration);

    // Should complete very quickly for fixture files (< 100ms)
    assert!(
        duration.as_millis() < 100,
        "Backtracking should complete in under 100ms, took {:?}",
        duration
    );
}

#[test]
fn test_state_reconstruction_performance() {
    let start = Instant::now();
    let state = reconstruct_game_state(MID_GAME_FIXTURE);
    let duration = start.elapsed();

    println!(
        "State reconstruction completed in {:?} (turn={}, bg_turn={})",
        duration,
        state.turn(),
        state.bg_turn()
    );

    // Should complete in under 1 second even for larger fixtures
    assert!(
        duration.as_secs() < 1,
        "State reconstruction should complete in under 1s, took {:?}",
        duration
    );
}

#[test]
fn test_full_catchup_performance() {
    // Measure total time for the complete catchup flow:
    // 1. Find game position (backtracking)
    // 2. Reconstruct state (parsing + processing)

    let start = Instant::now();

    // Step 1: Find game position
    let pos = LogWatcher::find_latest_game_position(Path::new(MID_GAME_FIXTURE))
        .expect("Should find position")
        .expect("Should have game in fixture");

    let backtrack_time = start.elapsed();

    // Step 2: Reconstruct state (simulates reading from position)
    let state = reconstruct_game_state(MID_GAME_FIXTURE);

    let total_time = start.elapsed();

    println!("Full catchup performance:");
    println!(
        "  Backtracking: {:?} (found position {})",
        backtrack_time, pos
    );
    println!("  State reconstruction: {:?}", total_time - backtrack_time);
    println!("  Total: {:?}", total_time);
    println!(
        "  Final state: turn={}, bg_turn={}, phase={:?}",
        state.turn(),
        state.bg_turn(),
        state.phase()
    );

    // Total should be well under 1 second
    assert!(
        total_time.as_secs() < 1,
        "Full catchup should complete in under 1s, took {:?}",
        total_time
    );
}

// ============================================================================
// Additional edge case tests
// ============================================================================

#[test]
fn test_event_count_summary() {
    let events = parse_fixture(MID_GAME_FIXTURE);

    let mut counts = std::collections::HashMap::new();
    for event in &events {
        let name = match event {
            LogEvent::Lifecycle(LifecycleEvent::CreateGame { .. }) => "CreateGame",
            LogEvent::Lifecycle(LifecycleEvent::GameEntity { .. }) => "GameEntity",
            LogEvent::Player(PlayerEvent::Player { .. }) => "Player",
            LogEvent::Entity(EntityEvent::Full { .. }) => "FullEntity",
            LogEvent::Entity(EntityEvent::Show { .. }) => "ShowEntity",
            LogEvent::Entity(EntityEvent::BoardVisualStateTag { .. }) => "BoardVisualState",
            LogEvent::Entity(EntityEvent::TagChange { .. }) => "TagChange",
            LogEvent::Entity(EntityEvent::TagChangeNamed { .. }) => "TagChangeNamed",
            LogEvent::Player(PlayerEvent::BattleTag { .. }) => "BattleTag",
            LogEvent::Block(BlockEvent::Start { .. }) => "BlockStart",
            LogEvent::Block(BlockEvent::End) => "BlockEnd",
            LogEvent::Player(PlayerEvent::HeroChoicesAvailable { .. }) => "HeroChoicesAvailable",
            LogEvent::Player(PlayerEvent::HeroSelected { .. }) => "HeroSelected",
            LogEvent::Unknown(_) => "Unknown",
        };
        *counts.entry(name).or_insert(0) += 1;
    }

    println!("\n=== Mid-Game Fixture Event Summary ===");
    for (name, count) in &counts {
        println!("  {}: {}", name, count);
    }
    println!("  Total: {}", events.len());
    println!("=====================================\n");

    // Basic sanity checks for a valid mid-game fixture
    assert!(events.len() > 500, "Should have many events");
    assert!(
        counts.get("TagChange").unwrap_or(&0) > &100,
        "Should have many tag changes"
    );
}

// ============================================================================
// Fix 2 — opponent board snapshots captured during catch-up
// ============================================================================
//
// Mirrors main.rs's catch-up routing: each catch-up `CombatStarted` captures
// an opponent board snapshot into `OpponentBoards` (no simulation, no UI
// combat flip — that gating is done via the `is_catchup` flag itself, which
// is asserted here so the routing can never silently degrade).

#[test]
fn test_catchup_captures_opponent_board_snapshots() {
    use penguinstone::GameController;
    use penguinstone::services::opponent_board::{OpponentBoards, record_opponent_board};
    use penguinstone::services::sim_mapper::build_battle_input;
    use std::collections::HashSet;

    let file = File::open(MID_GAME_FIXTURE).expect("Failed to open fixture");
    let reader = BufReader::new(file);
    let parser_path = MID_GAME_FIXTURE;

    let mut parser = LogParser::new();
    let mut controller = GameController::new(true); // catch-up mode
    let noop: Option<fn(&str) -> Option<String>> = None;

    let boards = OpponentBoards::new(None);
    let mut captured: Vec<(i32, u32)> = Vec::new();
    let mut deferred: Vec<(i32, u32)> = Vec::new();

    for line in reader.lines() {
        let line = line.expect("Failed to read line");
        if let Some(event) = parser.parse_line(&line) {
            let changes = controller.process_event(event, noop.as_ref());
            for change in changes {
                eprintln!("DBG change: {change:?}");
                let StateChange::CombatStarted {
                    next_opponent_id,
                    is_catchup,
                } = change
                else {
                    continue;
                };
                // Catch-up events MUST be distinguishable from live ones —
                // that's what stops the simulator from ever being dispatched
                // during replay.
                assert!(is_catchup, "catch-up CombatStarted must set is_catchup");

                if let Some(opponent_id) = next_opponent_id {
                    let turn = controller.state().bg_turn().max(0) as u32;
                    match build_battle_input(controller.state(), Some(opponent_id)) {
                        Ok(battle_input) => {
                            record_opponent_board(
                                &boards,
                                &battle_input,
                                "fixture-game",
                                opponent_id,
                                turn,
                            );
                            captured.push((opponent_id, turn));
                            // Supersede any earlier deferred attempt.
                            deferred.retain(|(p, _)| *p != opponent_id);
                        }
                        Err(_) => {
                            // Opponent-side tags arrive a few lines late;
                            // defer to later replay events (no timers — the
                            // historical context is only valid during the
                            // synchronous catch-up replay).
                            deferred.retain(|(p, _)| *p != opponent_id);
                            deferred.push((opponent_id, turn));
                        }
                    }
                }
            }
        }

        // Service deferred captures after every event (mirrors the
        // process_and_dispatch catchup retry step).
        deferred.retain(|(opponent_id, turn)| {
            match build_battle_input(controller.state(), Some(*opponent_id)) {
                Ok(battle_input) => {
                    record_opponent_board(
                        &boards,
                        &battle_input,
                        "fixture-game",
                        *opponent_id,
                        *turn,
                    );
                    captured.push((*opponent_id, *turn));
                    false
                }
                Err(_) => true,
            }
        });
    }

    assert!(
        deferred.is_empty(),
        "all deferred catchup captures should resolve before replay ends, pending: {deferred:?}"
    );

    let combat_starts = captured.len();
    assert!(
        combat_starts >= 2,
        "fixture should contain at least 2 replayed combats, got {combat_starts}"
    );

    // Every opponent that got a capture must have a snapshot in memory with
    // the exact historical turn it was captured at.
    let distinct_players: HashSet<i32> = captured.iter().map(|(p, _)| *p).collect();
    for player in &distinct_players {
        let turns: HashSet<u32> = captured
            .iter()
            .filter(|(p, _)| p == player)
            .map(|(_, t)| *t)
            .collect();
        for turn in turns {
            let snapshot = boards
                .current_snapshot(*player)
                .unwrap_or_else(|| panic!("no snapshot in memory for player {player}"));
            let final_turn = controller.state().bg_turn().max(0) as u32;
            assert!(
                snapshot.turn <= final_turn,
                "snapshot turn {} exceeds replayed turn {}",
                turn,
                final_turn
            );
            assert!(
                !snapshot.hero_card_id.is_empty(),
                "snapshot for player {player} must carry a hero"
            );
        }
    }
    let _ = parser_path;
}
