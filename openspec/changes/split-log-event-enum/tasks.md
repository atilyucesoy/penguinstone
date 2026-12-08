## 1. Define New Sub-Enums

- [x] 1.1 Add `LifecycleEvent` enum with `CreateGame` and `GameEntity` variants
- [x] 1.2 Add `EntityEvent` enum with `Full`, `Show`, and `TagChange` variants
- [x] 1.3 Add `PlayerEvent` enum with `Player`, `HeroChoicesAvailable`, `HeroSelected` variants
- [x] 1.4 Add `BlockEvent` enum with `Start` and `End` variants
- [x] 1.5 Derive `Debug`, `Clone`, `PartialEq` on all sub-enums

## 2. Refactor LogEvent Enum

- [x] 2.1 Add nested variants to `LogEvent`: `Lifecycle(LifecycleEvent)`, `Entity(EntityEvent)`, `Player(PlayerEvent)`, `Block(BlockEvent)`
- [x] 2.2 Keep `Unknown(String)` at top level
- [x] 2.3 Remove original flat variants from `LogEvent`

## 3. Update Parser Implementation

- [x] 3.1 Update `parse_content()` to return nested `LogEvent::Lifecycle` for CREATE_GAME and GameEntity
- [x] 3.2 Update `parse_content()` to return nested `LogEvent::Entity` for FULL_ENTITY, SHOW_ENTITY, TAG_CHANGE
- [x] 3.3 Update `parse_content()` to return nested `LogEvent::Block` for BLOCK_START, BLOCK_END
- [x] 3.4 Update `parse_content()` to return nested `LogEvent::Player` for Player events
- [x] 3.5 Update `parse_entity_choices_line()` to return nested `LogEvent::Player(PlayerEvent::HeroChoicesAvailable)`
- [x] 3.6 Update `parse_send_choices_line()` to return nested `LogEvent::Player(PlayerEvent::HeroSelected)`
- [x] 3.7 Update pending entity flush in `parse_line()` to use nested variants

## 4. Update GameController

- [x] 4.1 Update `process_event()` pattern matching to use nested `LogEvent::Lifecycle` patterns
- [x] 4.2 Update `process_event()` pattern matching to use nested `LogEvent::Entity` patterns
- [x] 4.3 Update `process_event()` pattern matching to use nested `LogEvent::Player` patterns
- [x] 4.4 Update `process_event()` pattern matching to use nested `LogEvent::Block` patterns

## 5. Update Tests

- [x] 5.1 Update `test_parse_tag_change` and `test_parse_tag_change_with_entity_block`
- [x] 5.2 Update `test_parse_create_game`
- [x] 5.3 Update `test_parse_block_start` and `test_parse_block_end`
- [x] 5.4 Update `game_entity_tests` module tests
- [x] 5.5 Update `multi_line_entity_tests` module tests
- [x] 5.6 Update `game_entity_block_tests` module tests
- [x] 5.7 Update `block_start_tests` module tests
- [x] 5.8 Update `hero_choice_tests` module tests
- [x] 5.9 Update `tests/integration_test.rs` pattern matching
- [x] 5.10 Update `tests/catchup_integration_test.rs` pattern matching

## 6. Add Re-exports and Verify

- [x] 6.1 Add `pub use` re-exports for sub-enums at module level
- [x] 6.2 Run `cargo test` to verify all 299 tests pass
- [x] 6.3 Run `cargo clippy` to ensure clean linting
