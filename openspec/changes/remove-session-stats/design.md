## Context

The session stats feature was implemented to track per-session game statistics (games played, average placement, top 4 rate). It consists of:
- A `SessionStats` data structure in the database layer
- A `SessionViewModel` for state management
- A `SessionPanel` UI component
- Configuration toggle `show_session_panel`

The user has determined this feature is not valuable and wants it removed to simplify the application.

## Goals / Non-Goals

**Goals:**
- Completely remove session stats functionality from the codebase
- Ensure clean compilation with no dead code
- Maintain backward compatibility with existing configs (ignore unknown fields)
- Update documentation to reflect the removal

**Non-Goals:**
- Database migration to remove session-related data (sessions table still needed for game tracking)
- Preserving any session stats functionality for future use
- Creating a replacement feature

## Decisions

### 1. Delete vs Disable
**Decision**: Delete all session stats code rather than disabling with feature flags.

**Rationale**: The user explicitly wants the feature removed, not hidden. Dead code creates maintenance burden and confusion.

**Alternatives considered**:
- Feature flag to hide: More complex, unnecessary for unwanted feature
- Deprecation period: Not needed for personal project

### 2. Handle Existing Config Files
**Decision**: Use `#[serde(default)]` behavior - unknown fields in TOML are ignored by default.

**Rationale**: Users with existing configs won't get errors. The `show_session_panel` field simply won't be read.

**Alternatives considered**:
- Migration script: Overkill for benign unused field
- Version bump config: Adds complexity for no benefit

### 3. Removal Order
**Decision**: Remove in dependency order (leaf nodes first):
1. UI panel (no dependents)
2. ViewModel (only panel depends on it)
3. Database struct/method (only viewmodel uses it)
4. Config field (only panel uses it)
5. Module exports
6. Documentation

**Rationale**: Ensures compilable intermediate states for easier debugging if issues arise.

### 4. Spec Files
**Decision**: Delete the `session-stats` and `session-panel` spec directories entirely.

**Rationale**: Specs for removed features should not remain. Keep spec directory clean.

## Risks / Trade-offs

**[Risk] Orphaned references in documentation**
→ Mitigation: Search all markdown files for "session" references and update

**[Risk] Breaking library consumers**
→ Mitigation: `SessionStats` was public export - this is acceptable breaking change as stated in proposal

**[Risk] Unused imports/dead code warnings**
→ Mitigation: Follow removal order carefully, run `cargo check` after each major removal

## Migration Plan

1. Remove UI components (panel, viewmodel)
2. Remove database code
3. Remove config field
4. Clean up exports
5. Delete spec directories
6. Update documentation
7. Run full test suite
8. Build and verify no warnings

No rollback strategy needed - this is a deletion that can be reverted via git if needed.
