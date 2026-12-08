## Why

The session stats feature (tracking games played, placement, top 4 rate per session) is not providing value to the user. The user has explicitly requested its removal to simplify the UI and reduce unnecessary complexity.

## What Changes

- **BREAKING**: Remove the session stats UI panel from the overlay
- **BREAKING**: Remove the `SessionStats` data structure and database query
- **BREAKING**: Remove the `SessionViewModel` state management
- **BREAKING**: Remove the `show_session_panel` configuration option
- Remove associated tests for session stats components
- Clean up module exports and documentation

## Capabilities

### New Capabilities
<!-- None - this is a removal change -->

### Modified Capabilities
- `session-stats`: Capability will be **DELETED** - no longer tracking session statistics
- `session-panel`: Capability will be **DELETED** - no longer displaying session panel
- `game-database`: Minor modification - remove `get_session_stats()` method
- `config-persistence`: Minor modification - remove `show_session_panel` field

## Impact

**Affected Code:**
- `src/ui/panels/session.rs` - DELETE entire file
- `src/ui/session_viewmodel.rs` - DELETE entire file
- `src/data/database.rs` - Remove `SessionStats` struct and `get_session_stats()` method
- `src/data/config.rs` - Remove `show_session_panel` field
- `src/main.rs` - Remove session panel initialization and registration
- `src/data/mod.rs` - Remove `SessionStats` re-export
- `src/lib.rs` - Remove `SessionStats` public export
- `src/ui/panels/mod.rs` - Remove session module

**Affected Documentation:**
- `docs/architecture/data-flow.md` - Remove session stats references
- `docs/architecture/components.md` - Remove session stats component documentation

**Breaking Changes:**
- Users with existing configs will have an unused `show_session_panel` field (benign)
- The `SessionStats` public API type will no longer exist
