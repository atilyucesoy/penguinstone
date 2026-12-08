## Context

The `LogEvent` enum in `src/services/log_parser.rs` currently has 11 flat variants:
- `CreateGame` - game lifecycle
- `FullEntity` - entity creation
- `ShowEntity` - entity reveal
- `TagChange` - entity state change
- `BlockStart` / `BlockEnd` - action blocks
- `Player` - player entity
- `GameEntity` - game entity
- `HeroChoicesAvailable` - hero selection start
- `HeroSelected` - hero selection end
- `Unknown` - unparsed lines

The `GameController` in `controller.rs` pattern matches on these events in `process_event()`. As Phase 5+ adds Quest/Trinket picking and Phase 6 adds Combat Simulator, more event types will be needed (quest offers, trinket offers, combat events, minion summons, etc.).

## Goals / Non-Goals

**Goals:**
- Group related events into domain-specific sub-enums for better organization
- Make pattern matching more expressive with nested destructuring
- Prepare codebase for Phase 5+ event additions without growing a massive flat enum
- Maintain all existing functionality - purely structural refactor

**Non-Goals:**
- Adding new event types (that's Phase 5+ work)
- Changing parsing logic or regex patterns
- Modifying the external interface of `LogParser`
- Adding new functionality to `GameController`

## Decisions

### Decision 1: Nested Enum Structure

**Choice:** Group events into 4 domain-specific sub-enums:

```rust
pub enum LogEvent {
    Lifecycle(LifecycleEvent),
    Entity(EntityEvent),
    Player(PlayerEvent),
    Block(BlockEvent),
    Unknown(String),
}

pub enum LifecycleEvent {
    CreateGame { game_entity_id: EntityId },
    GameEntity { entity_id: EntityId, tags: Vec<(GameTag, i32)> },
}

pub enum EntityEvent {
    Full { entity_id: EntityId, card_id: Option<String>, tags: Vec<(GameTag, i32)> },
    Show { entity_id: EntityId, card_id: String, tags: Vec<(GameTag, i32)> },
    TagChange { entity_id: EntityId, tag: GameTag, value: i32 },
}

pub enum PlayerEvent {
    Player { entity_id: EntityId, player_id: i32, name: String, account_hi: Option<u64>, account_lo: Option<u64> },
    HeroChoicesAvailable { choices: Vec<HeroChoice> },
    HeroSelected { entity_id: EntityId, card_id: String },
}

pub enum BlockEvent {
    Start { block_type: String, entity_id: EntityId },
    End,
}
```

**Alternatives considered:**
1. **Keep flat enum** - rejected because it will grow to 20+ variants by Phase 7
2. **Trait-based polymorphism** - rejected because enums are more idiomatic for sum types in Rust
3. **Two-level nesting only for large groups** - rejected for inconsistency

**Rationale:** 4 domains map cleanly to log structure. `Lifecycle` handles game start/end, `Entity` handles entity mutations, `Player` handles player-specific events, `Block` handles action grouping.

### Decision 2: Keep `Unknown` at Top Level

**Choice:** `Unknown(String)` stays in `LogEvent`, not nested.

**Rationale:** Unknown lines don't belong to any domain - they're a catch-all. Nesting would require choosing an arbitrary parent.

### Decision 3: Preserve Field Names in Sub-enums

**Choice:** Use descriptive variant names but keep original field structure.

```rust
// Before
LogEvent::FullEntity { entity_id, card_id, tags }

// After  
LogEvent::Entity(EntityEvent::Full { entity_id, card_id, tags })
```

**Rationale:** Minimizes changes to consuming code - field names remain identical.

### Decision 4: Add Type Aliases for Ergonomics

**Choice:** Re-export sub-enums at module level and add convenience methods.

```rust
pub use LogEvent::*;
pub use EntityEvent::*;
// etc.

impl LogEvent {
    pub fn is_entity(&self) -> bool { matches!(self, Self::Entity(_)) }
    pub fn is_lifecycle(&self) -> bool { matches!(self, Self::Lifecycle(_)) }
    // etc.
}
```

**Rationale:** Allows consuming code to import variants directly when desired.

## Risks / Trade-offs

**[Risk] Pattern matching becomes more verbose**
→ Mitigation: Re-export variants and use `use LogEvent::*` where appropriate. Nested patterns like `LogEvent::Entity(EntityEvent::Full { .. })` are more explicit but longer.

**[Risk] Breaking change for tests**
→ Mitigation: All test updates are within the same crate. Estimated 24 test updates in `log_parser.rs` and ~10 in `controller.rs`.

**[Trade-off] Additional indirection**
→ Accepted: Minimal runtime cost (enum discriminant). Clarity outweighs micro-optimization.

## Migration Plan

1. Add new sub-enums alongside existing `LogEvent` variants
2. Update `LogParser::parse_content()` to construct nested variants
3. Update `GameController::process_event()` pattern matches
4. Update all tests
5. Remove old flat variants (single commit)

**Rollback:** Git revert - no database or config changes.

## Open Questions

None - this is a well-scoped internal refactor following the pattern already established by `UiCommand` (which uses nested enums successfully).
