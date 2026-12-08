## Context

The `game_state.rs` module (147 lines of coverable code) contains the core game state tracking logic for Battlegrounds. Before extracting `GameController` from the 590-line `handle_event()` function in `main.rs`, we need to ensure this module has adequate test coverage.

**Current state:**
- Coverage: 88/147 lines = 59.9%
- Existing tests: 17 tests covering basic functionality
- Uncovered lines: 59 lines spanning getters, setters, `merge_player()`, and `opponent_names()`

**Uncovered code patterns (from tarpaulin):**
- Lines 190-218: Entity/game ID getters/setters
- Lines 223-233: Account ID methods
- Lines 259-260: `local_player_mut()`
- Lines 290, 303, 312-350: `merge_player()` branches
- Lines 384-387: `player_by_number_mut()`
- Lines 418-463: `opponent_names()` method

## Goals / Non-Goals

**Goals:**
- Achieve 80%+ line coverage on `src/core/game_state.rs`
- Test all public API methods
- Test edge cases in player deduplication (`merge_player`)
- Test new `opponent_names()` method
- Provide safety net for GameController extraction

**Non-Goals:**
- Modifying production code
- Testing UI components or other modules
- Achieving 100% coverage (diminishing returns)
- Integration/e2e testing

## Decisions

### 1. Test organization: Add to existing test module
**Decision:** Add new tests to the existing `#[cfg(test)] mod tests` in `game_state.rs`  
**Alternatives considered:**
- Separate test file - would fragment related tests
- Integration tests - overkill for unit testing getters/setters

**Rationale:** Keeps tests co-located with code, maintains current pattern

### 2. Test method granularity: One test per uncovered path
**Decision:** Add focused tests for each uncovered function/branch  
**Rationale:** Makes coverage gaps explicit and tests maintainable

### 3. Test naming: `test_<method>_<scenario>`
**Decision:** Follow existing convention: `test_player_by_hero_entity`, etc.  
**Rationale:** Consistency with existing 17 tests

## Risks / Trade-offs

| Risk | Mitigation |
|------|------------|
| Tests may not catch all edge cases | Focus on code paths identified by tarpaulin uncovered lines |
| Coverage metric may not reflect quality | Write meaningful assertions, not just line-touching tests |
| Tests may be brittle | Test public behavior, not implementation details |

## Test Plan

Add approximately 12-15 new tests:

1. **Getter/setter coverage:**
   - `test_entities_accessor` 
   - `test_game_entity_id_accessors`
   - `test_local_player_id_accessors`
   - `test_account_ids_accessors`

2. **Player lookup coverage:**
   - `test_local_player_mut`
   - `test_player_by_number_mut`

3. **merge_player() branches:**
   - `test_merge_player_entity_id_preference`
   - `test_merge_player_number_preference`
   - `test_merge_player_hero_entity_preference`
   - `test_merge_player_hero_card_preference`
   - `test_merge_player_name_preference`
   - `test_merge_player_leaderboard_preference`
   - `test_merge_player_is_local_propagation`

4. **opponent_names() coverage:**
   - `test_opponent_names_excludes_local_player`
   - `test_opponent_names_deduplicates_by_hero_entity`
