## Why

When the tracker starts while a Battlegrounds game is already in progress, it shows incorrect or no data because it only tails new log lines—missing the `CREATE_GAME` event and all prior game state. Users need the tracker to "catch up" and accurately display current game state regardless of when they launch it.

## What Changes

- Add log backtracking to find the most recent `CREATE_GAME` marker
- Implement historical event replay to reconstruct full `GameState` from past log entries
- Introduce a read-from-start mode for `LogWatcher` before switching to tail mode
- Add batch UI state sync for initial state reconstruction
- Handle partial/corrupt log files gracefully during catchup

## Capabilities

### New Capabilities

- `log-backtracking`: Find the most recent game start position in an existing log file by scanning for `CREATE_GAME` markers
- `state-reconstruction`: Replay historical log events to rebuild complete `GameState`, including entities, turns, phase, and players
- `catchup-ui-sync`: Batch-send reconstructed game state to UI layer after catchup completes

### Modified Capabilities

<!-- No existing specs require requirement changes - this is additive functionality -->

## Impact

- **Code**: `services/log_watcher.rs` (read modes), `services/log_parser.rs` (batch processing), `core/game_state.rs` (reconstruction), UI message handling
- **Performance**: Large log files (10MB+) must parse quickly; may need progress indication
- **User Experience**: Overlay becomes useful even when started mid-game
- **Dependencies**: No new external dependencies expected
