## Context

The overlay currently has a control bar at the top-right with toggle buttons (HG/CG) for the guide panels. The opponents list panel at the top-left has no hide/show toggle - it's always visible during a game.

The existing toggle pattern in `control_bar.rs`:
- Uses `Rc<Cell<ActiveGuide>>` for shared state between click handlers
- GTK `Label` with `GestureClick` controller for button behavior
- CSS classes for styling: `.control-bar-button`, `.control-bar-button.active`
- Main loop polls state via `active_guide()` and shows/hides windows accordingly

## Goals / Non-Goals

**Goals:**
- Add an "OP" (Opponents Panel) toggle button at the top-left that hides/shows the opponents list panel
- Match the visual style of existing HG/CG buttons
- Use the same toggle pattern: click to toggle visibility
- Panel should start VISIBLE by default (unlike guides which start hidden)

**Non-Goals:**
- Adding the button to the control bar (it would be too far from the opponents panel)
- Persisting the visibility state between games
- Keyboard shortcuts for the toggle

## Decisions

### Decision 1: Create a separate toggle bar for opponents (vs. extending control bar)

**Choice:** Create a small toggle button bar positioned at the top-left, separate from the control bar.

**Rationale:**
- The control bar is at the top-right - adding OP there would be confusing since the opponents panel is at the top-left
- User expects the toggle to be near the content it controls (like closing an X on a window)
- Keeps the control bar focused on guides (right-side panels)

**Alternative considered:** Add OP button to existing control bar
- Rejected: Would require user to move mouse across entire screen to toggle opponents panel

### Decision 2: Implement toggle button as part of OpponentListWindow

**Choice:** Add a small header row with "OP" toggle button inside `opponent_list.rs`, above the "Opponents" header.

**Rationale:**
- Simpler architecture - toggle state is local to the component
- Toggle button appears naturally as part of the opponents panel container
- When collapsed, only the toggle button row remains visible (not fully hidden)

**Alternative considered:** Create a separate `OpponentToggleWindow` 
- Rejected: More complex, requires additional window management and coordination

### Decision 3: Collapsed state shows minimal toggle bar

**Choice:** When collapsed, show only a small bar with "OP" button (not completely hidden).

**Rationale:**
- User needs a way to show the panel again
- Consistent with the idea of a collapsible panel
- Avoids needing to remember where to click to restore it

### Decision 4: Use `Rc<Cell<bool>>` for visibility state

**Choice:** Simple boolean state for "is panel content visible" managed internally.

**Rationale:**
- Binary state (visible/hidden) doesn't need an enum like `ActiveGuide`
- The toggle is internal to OpponentListWindow, not polled externally
- Simpler than the guide toggle which needs external coordination

## Risks / Trade-offs

**Risk:** Toggle button may not be visually distinct enough when panel is collapsed
→ Mitigation: Use "active" styling when panel is visible, inactive when hidden. Collapsed bar still has themed background.

**Risk:** Collapsed state positioning may be awkward
→ Mitigation: Keep same positioning - collapsed bar stays at same location, just smaller.
