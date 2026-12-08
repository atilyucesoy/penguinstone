# Tasks: Extract Game Controller

## 1. Module Setup

- [x] 1.1 Create `src/controller.rs` module file with module-level documentation
- [x] 1.2 Add `pub mod controller;` to `src/lib.rs`
- [x] 1.3 Define `StateChange` enum with all variants from spec

## 2. GameController Struct

- [x] 2.1 Define `GameController` struct with `state: GameState` and `is_catchup: bool` fields
- [x] 2.2 Implement `GameController::new(is_catchup: bool)` constructor
- [x] 2.3 Implement `GameController::state(&self) -> &GameState` accessor
- [x] 2.4 Implement `GameController::set_catchup(&mut self, is_catchup: bool)` for mode switching

## 3. Core Event Processing - CreateGame and TagChange basics

- [x] 3.1 Implement `process_event(&mut self, event: LogEvent, hero_name_resolver: Option<&dyn Fn(&str) -> Option<String>>) -> Vec<StateChange>` signature
- [x] 3.2 Handle `LogEvent::CreateGame` - reset state, emit `GameStarted` (unless catchup)
- [x] 3.3 Handle `GameTag::Turn` - update internal turn tracking
- [x] 3.4 Handle `GameTag::Step` value 1 - phase transition to HeroSelection

## 4. Phase Transitions

- [x] 4.1 Handle `GameTag::BoardVisualState=2` - transition to Combat, emit `CombatStarted`
- [x] 4.2 Handle `GameTag::BoardVisualState=1` after Combat - increment turn, transition to Recruit
- [x] 4.3 Handle `GameTag::BoardVisualState=1` after HeroSelection - transition to Recruit
- [x] 4.4 Handle `GameTag::BoardVisualState=1` during GameOver - recovery to Recruit

## 5. Game End Detection

- [x] 5.1 Handle `GameTag::PlayerLeaderboardPlace` for local player hero - elimination (5-8) after turn 5
- [x] 5.2 Handle `GameTag::PlayerLeaderboardPlace` for local player hero - winner (1) after turn 5
- [x] 5.3 Ensure game end detection is skipped during catchup mode

## 6. Player and Opponent Management

- [x] 6.1 Handle `LogEvent::Player` - create/merge BgPlayer, detect local player, emit `LocalPlayerIdentified`
- [x] 6.2 Handle `GameTag::PlayerLeaderboardPlace` for non-local entities - create opponent entries
- [x] 6.3 Handle `GameTag::NextOpponentPlayerId` - store next opponent ID
- [x] 6.4 Handle `GameTag::PlayerId` - fix player_number mapping
- [x] 6.5 Handle `GameTag::Damage` and `GameTag::Armor` for hero entities - emit `PlayerHealthChanged`
- [x] 6.6 Emit `OpponentListUpdated` when sufficient opponents exist

## 7. Entity Processing

- [x] 7.1 Handle `LogEvent::FullEntity` - create entity, set card_id and tags
- [x] 7.2 Handle `LogEvent::FullEntity` with BG hero - link to player by player_number
- [x] 7.3 Handle `LogEvent::ShowEntity` - update entity card_id and tags
- [x] 7.4 Handle `LogEvent::GameEntity` - set game entity ID and tags

## 8. Hero Selection Events

- [x] 8.1 Handle `LogEvent::HeroChoicesAvailable` - emit `HeroChoicesAvailable`
- [x] 8.2 Handle `LogEvent::HeroSelected` during HeroSelection - link hero, emit `HeroSelected`
- [x] 8.3 Handle `LogEvent::HeroSelected` outside HeroSelection - ignore (return empty)

## 9. Block Events and Unknown

- [x] 9.1 Handle `LogEvent::BlockStart` - no-op (reserved for future)
- [x] 9.2 Handle `LogEvent::BlockEnd` - no-op (reserved for future)
- [x] 9.3 Handle `LogEvent::Unknown` - ignore

## 10. Unit Tests for Controller

- [x] 10.1 Test `GameController::new()` initializes empty state
- [x] 10.2 Test `CreateGame` event resets state and emits `GameStarted`
- [x] 10.3 Test `CreateGame` in catchup mode does NOT emit `GameStarted`
- [x] 10.4 Test phase transitions: None → HeroSelection → Recruit → Combat → Recruit
- [x] 10.5 Test game end detection for elimination (position 5-8, turn >= 5)
- [x] 10.6 Test game end detection for winner (position 1, turn >= 5)
- [x] 10.7 Test GameOver recovery when BoardVisualState=1 received
- [x] 10.8 Test `Player` event creates BgPlayer and identifies local player
- [x] 10.9 Test `HeroChoicesAvailable` and `HeroSelected` event handling
- [x] 10.10 Test hero name resolver callback is invoked for opponent creation

## 11. Main.rs Integration

- [x] 11.1 Replace `GameState` creation with `GameController::new(is_catchup)`
- [x] 11.2 Create adapter function to map `StateChange` to `UiMessage` sends
- [x] 11.3 Update `handle_event()` to call `controller.process_event()` and dispatch state changes
- [x] 11.4 Pass hero name resolver (card_db closure) to process_event
- [x] 11.5 Handle `LocalPlayerIdentified` - trigger HSReplay account ID setup
- [x] 11.6 Handle `HeroChoicesAvailable` - spawn async API fetch task
- [x] 11.7 Remove duplicated game logic from main.rs (now in controller)

## 12. Verification

- [x] 12.1 Run `cargo test` - all existing tests pass (229 tests)
- [x] 12.2 Run `cargo clippy` - no warnings
- [x] 12.3 Run rust-skills code review
- [ ] 12.4 Manual test: start tracker mid-game, verify catchup works
- [ ] 12.5 Manual test: full game flow (hero selection → combat → recruit cycles → game end)

