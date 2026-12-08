## Why

The current `LogEvent` enum is a flat structure with 11 variants that will become unwieldy as Battlegrounds mechanics grow (Trinkets, Quests, Anomalies, Spells). Splitting into nested domain-specific enums improves code organization, maintainability, and makes it easier to extend for Phase 5+ features (Quest/Trinket stats, Combat Simulator).

## What Changes

- Refactor flat `LogEvent` enum into nested structure with domain-specific sub-enums
- Group events by domain: Lifecycle (game start/end), Entity (create/update/reveal), Player (player info, hero selection), Block (action grouping)
- Keep `Unknown(String)` variant at top level for unrecognized log lines
- Update all pattern matching in `controller.rs` and `main.rs` to use nested patterns
- Preserve all existing functionality - purely structural refactor

## Capabilities

### New Capabilities

- `log-event-domains`: Nested enum structure for domain-specific log event categorization

### Modified Capabilities

None - this is a pure internal refactor with no spec-level behavior changes.

## Impact

- **Code**: `src/services/log_parser.rs` - enum definition and all event construction
- **Code**: `src/controller.rs` - all `LogEvent` pattern matching in `process_event()`
- **Code**: `src/main.rs` - any direct `LogEvent` handling (minimal)
- **Tests**: All 24 log parser tests need pattern updates
- **Tests**: Controller tests that match on `LogEvent` need updates
- **APIs**: No external API changes - internal refactor only
- **Breaking**: None - `LogEvent` is internal to the crate
