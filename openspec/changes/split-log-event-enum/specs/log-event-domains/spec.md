## ADDED Requirements

### Requirement: Domain-specific log event enums

The log parser SHALL emit events grouped into domain-specific nested enums:
- `LifecycleEvent` for game creation and entity lifecycle
- `EntityEvent` for entity creation, reveal, and state changes
- `PlayerEvent` for player identification and hero selection
- `BlockEvent` for action block boundaries

#### Scenario: Lifecycle events grouped correctly
- **WHEN** a `CREATE_GAME` or `GameEntity` line is parsed
- **THEN** the parser SHALL return `LogEvent::Lifecycle(LifecycleEvent::*)` variant

#### Scenario: Entity events grouped correctly
- **WHEN** a `FULL_ENTITY`, `SHOW_ENTITY`, or `TAG_CHANGE` line is parsed
- **THEN** the parser SHALL return `LogEvent::Entity(EntityEvent::*)` variant

#### Scenario: Player events grouped correctly
- **WHEN** a `Player`, `HeroChoicesAvailable`, or `HeroSelected` event is emitted
- **THEN** the parser SHALL return `LogEvent::Player(PlayerEvent::*)` variant

#### Scenario: Block events grouped correctly
- **WHEN** a `BLOCK_START` or `BLOCK_END` line is parsed
- **THEN** the parser SHALL return `LogEvent::Block(BlockEvent::*)` variant

### Requirement: Unknown variant at top level

The `LogEvent` enum SHALL contain an `Unknown(String)` variant at the top level for unparsed log lines.

#### Scenario: Unknown lines not nested
- **WHEN** a log line cannot be parsed into a known event type
- **THEN** the parser SHALL return `LogEvent::Unknown(line)` (not nested in any sub-enum)

### Requirement: Field preservation in nested variants

Each nested event variant SHALL preserve the same field names and types as the original flat `LogEvent` variant.

#### Scenario: FullEntity fields preserved
- **WHEN** a `FULL_ENTITY` line is parsed
- **THEN** the `EntityEvent::Full` variant SHALL contain `entity_id: EntityId`, `card_id: Option<String>`, `tags: Vec<(GameTag, i32)>`

#### Scenario: TagChange fields preserved
- **WHEN** a `TAG_CHANGE` line is parsed
- **THEN** the `EntityEvent::TagChange` variant SHALL contain `entity_id: EntityId`, `tag: GameTag`, `value: i32`

#### Scenario: Player fields preserved
- **WHEN** a `Player` line is parsed
- **THEN** the `PlayerEvent::Player` variant SHALL contain `entity_id`, `player_id`, `name`, `account_hi`, `account_lo`

### Requirement: GameController compatibility

The `GameController::process_event()` method SHALL pattern match on nested `LogEvent` variants without changing its externally observable behavior.

#### Scenario: Game start detection unchanged
- **WHEN** `LogEvent::Lifecycle(LifecycleEvent::CreateGame { .. })` is received
- **THEN** the controller SHALL emit `StateChange::GameStarted` (same as before refactor)

#### Scenario: Tag changes processed correctly
- **WHEN** `LogEvent::Entity(EntityEvent::TagChange { .. })` with phase-related tags is received
- **THEN** the controller SHALL emit appropriate phase change events (unchanged behavior)
