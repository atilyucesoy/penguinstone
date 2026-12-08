## 1. Define New Enum Structure

- [x] 1.1 Define `GameCommand` enum with all game lifecycle variants in `viewmodel.rs`
- [x] 1.2 Define `HeroPickingCommand` enum with all hero picking variants in `viewmodel.rs`
- [x] 1.3 Define `WindowCommand` enum with all window/geometry variants in `viewmodel.rs`
- [x] 1.4 Define `OpponentCommand` enum with all opponent tracking variants in `viewmodel.rs`
- [x] 1.5 Define `SessionCommand` enum with session recording variant in `viewmodel.rs`
- [x] 1.6 Define `UiCommand` top-level enum wrapping all domain enums in `viewmodel.rs`
- [x] 1.7 Add `pub type UiMessage = UiCommand` type alias for backward compatibility

## 2. Update UiSender Helper Methods

- [x] 2.1 Update `send_turn_changed` to use `UiCommand::Game(GameCommand::TurnChanged(...))`
- [x] 2.2 Update `send_game_started` to use `UiCommand::Game(GameCommand::Started { ... })`
- [x] 2.3 Update `send_game_ended` to use `UiCommand::Game(GameCommand::Ended)`
- [x] 2.4 Update `send_catchup_complete` to use `UiCommand::Game(GameCommand::CatchupComplete { ... })`

## 3. Update Message Construction Sites

- [x] 3.1 Update direct `UiMessage::*` construction in `main.rs` to use nested enums
- [x] 3.2 Export nested enums from `ui/mod.rs`

## 4. Update Message Handlers

- [x] 4.1 Update `GameViewModel::handle_message` to match on nested enum structure
- [x] 4.2 Update GTK message handler in `main.rs` to use nested pattern matching

## 5. Verification

- [x] 5.1 Run `cargo build` and fix any compilation errors
- [x] 5.2 Run `cargo clippy` and address any warnings
- [x] 5.3 Run `cargo test` - all 283 tests pass
- [ ] 5.4 Manual test: start overlay, detect HS process, verify visibility
- [ ] 5.5 Manual test: run game, verify turn display and phase detection
