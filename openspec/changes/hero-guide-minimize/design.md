## Context

The hero picking panel currently uses the `Panel` trait and is embedded in the main click-through overlay. Unlike composition guides (which is a standalone layer-shell window), the hero picking panel doesn't have minimize/maximize functionality.

The composition guides implementation uses a two-window approach:
1. A main window showing the full panel content
2. A small restore button window shown when minimized

Both windows use layer-shell for Wayland overlay positioning. The visibility of each window is toggled based on the `minimized` state in the viewmodel.

**Current architecture difference:**
- `CompositionGuidesWindow`: Standalone window with layer-shell, NOT using Panel trait
- `HeroPickingPanel`: Uses Panel trait, embedded in main overlay

## Goals / Non-Goals

**Goals:**
- Add minimize button to hero picking panel header
- Create restore button window for minimized state
- Convert hero picking from embedded Panel to standalone window architecture
- Maintain consistent UX with composition guides minimize behavior
- Position restore button at top-right (where hero picking panel appears)

**Non-Goals:**
- Persist minimize state between sessions (will default to expanded)
- Add animations or transitions for minimize/restore
- Change any hero stats or guide display logic

## Decisions

### Decision 1: Convert to standalone window architecture

**Choice**: Convert `HeroPickingPanel` from `Panel` trait implementation to standalone `Window` similar to `CompositionGuidesWindow`.

**Rationale**: 
- The Panel trait is designed for click-through overlay widgets. Minimize/restore buttons need to be clickable.
- The two-window approach (main panel + restore button) requires independent window management.
- Following the composition guides pattern ensures consistency and reuses proven architecture.

**Alternative considered**: Keep as Panel and add separate minimize button as another panel.
- Rejected: Would require coordinating visibility across multiple panels and overlay, adding complexity.

### Decision 2: Position restore button at top-left (matching hero panel position)

**Choice**: Position the minimized restore button at top-left with appropriate margins.

**Rationale**:
- Hero picking panel appears at top-left during hero selection phase
- Restore button should appear where users expect to find the panel
- Composition guides restore button is at bottom-right, matching its panel position

### Decision 3: Separate window namespace for layer-shell

**Choice**: Use `battlegrounds-tracker-hero-picking` and `battlegrounds-tracker-hero-picking-minimized` as layer-shell namespaces.

**Rationale**:
- Follows composition guides pattern
- Allows window manager to identify and handle each window appropriately
- Enables future window-specific configuration

### Decision 4: State management in viewmodel

**Choice**: Add `minimized: bool` field to `HeroPickingViewModel` with getter/setter methods.

**Rationale**:
- Consistent with `CompositionGuidesViewModel` pattern
- Centralizes state management
- Allows UI to react to state changes via periodic timer

## Risks / Trade-offs

**Risk 1**: Breaking existing hero panel integration with main overlay
→ **Mitigation**: Update `main.rs` to create and manage `HeroPickingWindow` similar to `CompositionGuidesWindow`. Remove Panel registration.

**Risk 2**: Hero panel positioning might differ between embedded panel and standalone window
→ **Mitigation**: Use layer-shell anchors and margins matching current panel position (top-left area).

**Risk 3**: Click-through behavior change - standalone window will be clickable
→ **Mitigation**: This is actually desired for minimize button. The panel content area doesn't need click-through since there's no game UI underneath the hero selection area.

**Trade-off**: Increased code duplication with composition guides window
→ **Accepted**: The pattern is proven and maintainable. Could extract shared minimize/restore window utilities in future refactoring.
