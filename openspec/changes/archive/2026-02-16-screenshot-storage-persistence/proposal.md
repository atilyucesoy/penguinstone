## Why

When the tracker crashes or is restarted mid-game, screenshots from before the crash are inaccessible because a new timestamp-based folder is created on each tracker start. This breaks the opponent board preview feature during catchup scenarios.

## What Changes

- Use game-derived ID (timestamp from first log line of game session) instead of tracker-start timestamp for screenshot folder naming
- Implement recovery of existing screenshots when catching up to an in-progress game
- Add explicit cleanup on normal game end while preserving screenshots on crash for recovery
- Clean up stale screenshot folders (>24 hours old) on startup

## Capabilities

### New Capabilities
- `screenshot-recovery`: Ability to detect and reuse existing screenshot folders when catching up to an in-progress game

### Modified Capabilities
- `opponent-board-capture`: Changing how screenshot storage is identified (game-based ID instead of tracker-start timestamp) and when cleanup occurs

## Impact

- `src/services/screen_capture.rs` - `ScreenshotStorage` struct changes:
  - `new()` signature to accept game-derived identifier
  - Add `find_existing()` method for recovery
  - Add `cleanup_stale()` method for old folder removal
  - Separate `cleanup()` from `Drop` to allow explicit vs automatic cleanup
- `src/main.rs` - Changes to storage initialization:
  - Pass game timestamp instead of `generate_game_id()`
  - Call recovery logic during catchup
  - Explicit cleanup call on `GameEnded`
- `src/controller.rs` or `src/core/game_state.rs` - May need to expose game start timestamp
