## Context

The `handle_event()` function in `main.rs` (lines 784-1377, ~590 lines) currently handles all game logic:
- Entity tag updates and state mutations
- Phase detection (HeroSelection, Recruit, Combat, GameOver)
- BG turn counting (only increments on combat→recruit transitions)
- Game end detection (leaderboard positions 5-8 = eliminated, 1 = winner after turn 5)
- Player creation and hero linking
- UI message dispatch

This mixing of concerns means:
1. Game logic cannot be unit tested without mocking `async_channel::Sender`
2. Any UI framework change requires rewriting game logic
3. `main.rs` is difficult to reason about and extend

Current data flow:
```
LogParser → LogEvent → handle_event() → GameState mutations + UiMessage sends
```

Target data flow:
```
LogParser → LogEvent → GameController::process_event() → StateChange[]
                              ↓
                        main.rs adapter → UiMessage sends
```

## Goals / Non-Goals

**Goals:**
- Extract all game state logic into `GameController` struct
- Make game logic unit-testable without UI dependencies
- Define `StateChange` enum as UI-neutral contract
- Reduce `handle_event()` to a thin mapping layer (~50 lines)
- Preserve all existing behavior exactly (pure refactor)

**Non-Goals:**
- Change any existing functionality or fix bugs
- Add new features (session tracking, etc.)
- Refactor `UiMessage` enum (deferred to Priority 3)
- Add bounded channel (Priority 2, separate change)
- Move API calls into controller (HSReplay calls stay in main.rs)

## Decisions

### 1. Controller owns GameState

**Decision:** `GameController` will own `GameState` and expose only immutable accessors.

**Rationale:** Single ownership eliminates shared mutable state concerns. The controller becomes the single source of truth for game state.

**Alternatives considered:**
- Pass `&mut GameState` to controller methods: Rejected because it doesn't solve the "logic scattered across main.rs" problem
- Controller returns new state (functional): Rejected as too invasive for a refactor

### 2. StateChange enum granularity

**Decision:** One `StateChange` variant per distinct UI update need:

```rust
pub enum StateChange {
    GameStarted,
    GameEnded { placement: Option<i32> },
    PhaseChanged(BgPhase),
    TurnAdvanced(u32),
    HeroSelectionStarted,
    RecruitStarted,
    CombatStarted { next_opponent_id: Option<i32> },
    HeroChoicesAvailable { choices: Vec<HeroChoice> },
    HeroSelected { entity_id: u32, card_id: String },
    OpponentListUpdated { player_numbers: Vec<i32>, player_names: HashMap<i32, String> },
    LocalPlayerIdentified { entity_id: i32, account_hi: u64, account_lo: u64 },
    PlayerHealthChanged { player_number: i32, health: i32 },
}
```

**Rationale:** Each variant maps 1:1 to a `UiMessage` variant, making the adapter trivial. We don't need more abstraction than necessary.

**Alternatives considered:**
- Fewer, more abstract events: Rejected because it would require the adapter to contain logic
- Returning diffs/patches: Over-engineered for current needs

### 3. Keep CardDatabase dependency external

**Decision:** The controller will NOT own `CardDatabase`. Hero name resolution happens in the caller, passed into controller where needed.

**Rationale:** `CardDatabase` is static data loaded once, not game state. Keeping it external:
- Simplifies controller testing (no need to mock card DB)
- Follows single responsibility (controller manages game logic only)
- Matches current architecture where card DB is passed to `handle_event()`

**Alternative:** Controller owns CardDatabase - rejected as unnecessary coupling

### 4. Catchup mode as constructor parameter

**Decision:** Create controller with `GameController::new(is_catchup: bool)`. Some state changes (GameStarted, CaptureOpponentBoard) are skipped during catchup.

**Rationale:** Catchup behavior is a core part of game logic, not UI concern. The controller should know whether to emit certain events.

**Alternative:** Pass `is_catchup` to each `process_event()` call - rejected as repetitive

### 5. Module location

**Decision:** Place controller in `src/controller.rs` as a new top-level module.

**Rationale:** The controller is a major component that orchestrates core logic. It doesn't belong in `core/` (which is pure data types) or `services/` (which is I/O).

## Risks / Trade-offs

### Risk 1: Behavior drift during refactor
**Mitigation:** 
- Existing integration tests cover game flow
- Add unit tests for controller before modifying main.rs
- Manual testing after refactor

### Risk 2: StateChange enum may need extensions
**Mitigation:** Enum is internal to the crate, can be extended without breaking changes. We can add variants as needed.

### Risk 3: Performance overhead from Vec<StateChange>
**Mitigation:** 
- Typical event produces 1-3 state changes
- Vec allocation is negligible compared to log parsing
- Could use SmallVec if profiling shows issues (unlikely)

## Implementation Order

1. Create `src/controller.rs` with `StateChange` enum and `GameController` struct
2. Move game logic from `handle_event()` into `GameController::process_event()`
3. Add unit tests for controller
4. Update `main.rs` to use controller + simple adapter
5. Verify all existing tests pass
6. Run rust-skills review
