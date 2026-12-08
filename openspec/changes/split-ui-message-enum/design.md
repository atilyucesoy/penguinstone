## Context

The `UiMessage` enum in `src/ui/viewmodel.rs` currently has 23 variants serving as the single communication channel from the tokio background thread to the GTK4 main loop. These variants mix concerns:

- **Game lifecycle**: `GameStarted`, `GameEnded`, `TurnChanged`, phase changes
- **Hero picking**: `HeroChoicesAvailable`, `HeroStatsLoaded`, `HeroGuidesLoaded`, `HeroSelected`
- **Window management**: `HearthstoneRunning`, `HearthstoneStopped`, `GeometryChanged`, `GeometryLost`
- **Opponent tracking**: `OpponentListUpdated`, `OpponentHoverEnter`, `OpponentHoverLeave`, `CaptureOpponentBoard`
- **Session tracking**: `GameRecorded`

The handler in `main.rs` matches on all variants in one large block, making it difficult to understand which subsystem handles which messages.

## Goals / Non-Goals

**Goals:**
- Group related message variants into domain-specific enums
- Improve code discoverability by organizing messages by subsystem
- Make the match handlers easier to read and maintain
- Prepare the codebase for future expansion (combat sim, trinkets, etc.)

**Non-Goals:**
- Change any runtime behavior
- Modify the channel mechanism (stays as bounded async_channel)
- Split into multiple channels (single channel, nested enum)
- Add new message types in this change

## Decisions

### 1. Single top-level enum with nested domain enums

**Choice:** Use `UiCommand` as a wrapper enum with variants that contain domain-specific enums.

```rust
pub enum UiCommand {
    Game(GameCommand),
    HeroPicking(HeroPickingCommand),
    Window(WindowCommand),
    Opponent(OpponentCommand),
    Session(SessionCommand),
}
```

**Alternatives considered:**
- **Multiple channels**: More complex, harder to reason about ordering
- **Flat enum with prefixes**: No better than current state
- **Trait objects**: Unnecessary indirection for simple message passing

**Rationale:** Single channel preserves message ordering guarantees. Nested enums provide logical grouping without runtime overhead.

### 2. Domain groupings

| Domain | Variants | Handler Location |
|--------|----------|------------------|
| `GameCommand` | `TurnChanged`, `Started`, `Ended`, `HeroSelectionStarted`, `CombatStarted`, `RecruitStarted`, `CatchupComplete` | `GameViewModel` |
| `HeroPickingCommand` | `ChoicesAvailable`, `StatsLoaded`, `GuidesLoaded`, `DbfIdsResolved`, `StatsError`, `Selected` | `HeroPickingViewModel` |
| `WindowCommand` | `HearthstoneRunning`, `HearthstoneStopped`, `GeometryChanged`, `GeometryLost` | `main.rs` overlay visibility |
| `OpponentCommand` | `ListUpdated`, `HoverEnter`, `HoverLeave`, `CaptureBoard` | Opponent/screenshot subsystem |
| `SessionCommand` | `GameRecorded` | `SessionViewModel` |

### 3. Type alias for backward compatibility during migration

**Choice:** Keep `UiMessage` as a type alias to `UiCommand` temporarily.

```rust
pub type UiMessage = UiCommand;
```

**Rationale:** Allows incremental migration of call sites. Can be removed once all code uses `UiCommand` directly.

### 4. Update UiSender helper methods

**Choice:** Update existing helper methods to construct nested enums internally.

```rust
impl UiSender {
    pub fn send_turn_changed(&self, turn: u32) -> Result<...> {
        self.send(UiCommand::Game(GameCommand::TurnChanged(turn)))
    }
}
```

**Rationale:** Callers using helper methods don't need changes. Only direct `UiMessage::*` construction sites need updates.

## Risks / Trade-offs

| Risk | Mitigation |
|------|------------|
| Larger match statements (two levels) | Use nested match or `if let` patterns to keep handlers focused |
| Longer type paths (`UiCommand::Game(GameCommand::TurnChanged)`) | Helper methods hide complexity; use imports where needed |
| Merge conflicts if other changes in flight | None currently; single developer |

## Migration Plan

1. Define new nested enums alongside existing `UiMessage`
2. Add type alias `pub type UiMessage = UiCommand`
3. Update `UiSender` helper methods to construct nested enums
4. Update direct construction sites in `controller.rs` and `main.rs`
5. Update match handlers in `main.rs` to use nested pattern matching
6. Update `GameViewModel::handle_message` for new structure
7. Remove type alias once migration complete
8. Run `cargo build` and `cargo clippy` to verify
9. Manual test: start overlay, detect game, verify all features work

## Open Questions

None - this is a straightforward mechanical refactor.
