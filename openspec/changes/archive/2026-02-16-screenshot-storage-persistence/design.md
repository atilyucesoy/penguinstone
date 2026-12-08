## Context

The screenshot storage system currently uses `ScreenshotStorage::generate_game_id()` which generates a timestamp based on when the tracker starts, not when the game started. This creates a new folder each time the tracker is (re)started, even if it's catching up to an existing game.

Current folder pattern: `/tmp/battlegrounds-tracker/screenshots/game_<tracker_start_millis>/`

This breaks screenshot recovery during catchup because:
1. Tracker crash mid-game → restart → new folder → no screenshots found
2. Manual restart mid-game → same problem
3. Old folders accumulate in /tmp without cleanup

## Goals / Non-Goals

**Goals:**
- Screenshots persist across tracker restarts for the same game session
- Recovery of existing screenshots when catching up to an in-progress game  
- Cleanup of stale screenshot folders on startup
- Explicit cleanup on normal game end (not just Drop)

**Non-Goals:**
- Permanent screenshot archiving across sessions (this is temp storage only)
- Cross-game screenshot browsing/history
- Screenshot compression or optimization

## Decisions

### Decision 1: Use log timestamp as game identifier

**Choice**: Parse the timestamp from the first log line of the game (around CREATE_GAME) and use it as the stable game ID.

**Rationale**: This timestamp comes from the log file, which is stable across tracker restarts. The same game session will always have the same CREATE_GAME timestamp regardless of when/how many times the tracker starts.

**Alternatives considered**:
- Use game_entity_id → Rejected: Entity IDs are always small integers (1) and not unique across games
- Generate random UUID at game start and store it → Rejected: Would need additional state persistence
- Use log file modification timestamp → Rejected: Changes when log grows, not stable

**Format**: `game_<YYYYMMDD>_<HHMMSS>_<millis>` extracted from log line format `D HH:MM:SS.mmmmmmm`

### Decision 2: Folder structure

**Choice**: `/tmp/battlegrounds-tracker/screenshots/<game_id>/opponent_<player_id>.png`

**Rationale**: 
- Organized under a common base dir for easier stale cleanup
- Game ID subfolder groups all screenshots for one game
- Player ID in filename allows direct lookup

### Decision 3: Recovery mechanism

**Choice**: Add `ScreenshotStorage::find_or_create(game_id)` that:
1. Checks if folder for game_id already exists
2. If yes, scans for existing `opponent_*.png` files and rebuilds `capture_turns` map
3. If no, creates new folder

**Rationale**: Minimal changes to existing code - just change constructor call site.

### Decision 4: Stale folder cleanup

**Choice**: Clean up folders older than 24 hours on tracker startup.

**Rationale**: 
- 24 hours is enough time for any reasonable game session + debugging
- Cleanup at startup is non-blocking and doesn't affect game performance
- Only deletes from battlegrounds-tracker subdirectory, not all of /tmp

### Decision 5: Explicit cleanup vs Drop

**Choice**: 
- Remove automatic cleanup from `Drop` implementation
- Add explicit `cleanup()` call on `GameEnded` 
- Keep `cleanup()` method for manual use

**Rationale**: Drop-based cleanup was causing screenshots to be deleted on panic/crash, preventing recovery. Explicit cleanup gives control to the application logic.

## Risks / Trade-offs

**[Risk] Log timestamp parsing complexity** → Parse timestamp from log lines using existing regex, fallback to generate_game_id() if parsing fails

**[Risk] Screenshot folder leaks if cleanup fails** → 24-hour stale cleanup catches most cases; /tmp is also cleared by OS eventually

**[Risk] Player ID mismatch after recovery** → Player IDs come from log parsing which is deterministic, should match

**[Trade-off] Slightly more disk usage** → Screenshots persist until explicit cleanup or stale cleanup; acceptable for temp storage
