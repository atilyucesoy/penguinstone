## Why

The `handle_event()` function in `main.rs` has grown to ~590 lines mixing game logic (phase detection, game end detection, turn counting) with UI concerns (sending `UiMessage` variants). This violates single responsibility, makes game logic untestable without GTK, and blocks UI framework portability. Extracting a `GameController` is the highest priority tech debt item (Priority 1 in tech-debt.md) and a prerequisite for Phase 4 (Session Tracking).

## What Changes

- **Extract** all game state mutation logic from `main.rs:handle_event()` into a new `GameController` struct in `src/controller.rs`
- **Introduce** a `StateChange` enum representing UI-neutral state transitions (turn changes, phase changes, game start/end, etc.)
- **Decouple** game logic from `UiMessage` - the controller returns `Vec<StateChange>` instead of sending messages directly
- **Relocate** game end detection logic (leaderboard position checks) from UI layer to controller
- **Relocate** BG turn counting logic (combat/recruit phase transitions) to controller
- **Simplify** `main.rs` to a thin adapter that maps `StateChange` to `UiMessage`

## Capabilities

### New Capabilities
- `game-controller`: Core game state processing that transforms `LogEvent` into `Vec<StateChange>`, owning all game logic independent of UI

### Modified Capabilities
- None (this is a pure refactor - external behavior remains identical)

## Impact

- **Code affected**: 
  - `src/main.rs` - `handle_event()` reduced from ~590 lines to ~50 lines (adapter only)
  - New `src/controller.rs` module (~400-500 lines)
  - `src/lib.rs` - add `pub mod controller`
- **APIs**: No external API changes
- **Dependencies**: No new dependencies
- **Testing**: Game logic becomes unit-testable without GTK4 mocks
- **Breaking changes**: None - this is internal refactoring
