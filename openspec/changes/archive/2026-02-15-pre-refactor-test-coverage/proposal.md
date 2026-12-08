## Why

Before extracting `GameController` from the 590-line `handle_event()` function (critical tech debt), we need to ensure the game state logic has adequate test coverage (80%+). The `game_state.rs` module currently has only 59.9% coverage (88/147 lines), making it risky to refactor. This change adds comprehensive tests to protect against regressions during the GameController extraction.

## What Changes

- Add unit tests for all untested `GameState` methods (getters, setters, player lookups)
- Add tests for `merge_player()` logic edge cases
- Add tests for `opponent_names()` method
- Add tests for account ID tracking
- Achieve 80%+ line coverage on `src/core/game_state.rs`
- No production code changes - tests only

## Capabilities

### New Capabilities
- `game-state-tests`: Comprehensive unit test suite for GameState and BgPlayer types covering all public APIs and edge cases

### Modified Capabilities
<!-- No existing spec changes needed - this is pure test addition -->

## Impact

- **Affected code**: `src/core/game_state.rs` (tests module only)
- **Risk**: Low - no production code changes
- **Benefit**: Enables safe extraction of GameController (Priority 1 tech debt)
- **Coverage target**: game_state.rs from 59.9% to 80%+
