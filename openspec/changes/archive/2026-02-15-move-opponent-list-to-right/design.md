## Context

The `OpponentListWindow` is a standalone layer-shell window that displays opponents during Battlegrounds games. Currently it is anchored to the left edge with margins from top/left. This causes overlap with the `HeroPickerPanel` which also appears on the left side.

**Current positioning code** (opponent_list.rs lines 84-92):
```rust
window.set_anchor(Edge::Top, true);
window.set_anchor(Edge::Left, true);    // LEFT anchor
window.set_anchor(Edge::Bottom, false);
window.set_anchor(Edge::Right, false);
window.set_margin(Edge::Top, 100);
window.set_margin(Edge::Left, 20);      // LEFT margin
```

**Current geometry update** (lines 251-261):
```rust
let margin_left = game_x - mon_geom.x() + 10;  // Relative to game window left edge
self.window.set_margin(Edge::Left, margin_left);
```

## Goals / Non-Goals

**Goals:**
- Move opponent list to right side of the screen (below turn tracker area)
- Ensure popup for opponent board screenshots appears to the LEFT of the list (not right, which would be off-screen)
- Maintain correct positioning relative to the Hearthstone window when geometry updates

**Non-Goals:**
- Changing the turn tracker position
- Changing the hero picker position
- Adding configuration for panel positions (future work)
- Changing the popup window behavior beyond positioning

## Decisions

### 1. Use Right Edge Anchoring

**Decision:** Change layer-shell anchors from Left to Right.

**Rationale:** This is the standard way to position layer-shell windows on the right side. The anchor determines which edge the window "sticks to" and margins then offset from that edge.

**Alternative considered:** Using absolute X position - rejected because layer-shell margins work relative to anchored edge, not absolute coordinates.

### 2. Calculate Right Margin from Game Window

**Decision:** In `update_geometry()`, calculate margin from right edge of game window to right edge of monitor.

**Formula:**
```rust
// game_right is the right edge of the game window
let game_right = game_x + game_width as i32;
// margin_right is distance from game's right edge to monitor's right edge, plus offset
let margin_right = (mon_geom.x() + mon_geom.width()) - game_right + 10;
```

**Rationale:** This ensures the opponent list stays inside the game window's bounds on the right side, mirroring how left positioning worked.

### 3. Move Popup to Left of List

**Decision:** Change popup X offset from `+220` (right of list) to `-350` (left of list).

**Rationale:** When the list is on the right edge, showing popup to the right would push it off-screen. The popup (~350px wide) should appear to the left of the list.

### 4. Update set_position Method Signature

**Decision:** Change `margin_left` parameter to `margin_right` for clarity.

**Rationale:** The method signature should reflect what it actually configures. Callers need to know they're setting right margin, not left.

## Risks / Trade-offs

| Risk | Mitigation |
|------|------------|
| Popup positioning may be off on different monitor sizes | The 350px offset is conservative; could make dynamic based on popup size in future |
| `get_screen_coords` still returns left margin | This function only used for popup positioning; we'll adjust the caller to handle right-side positioning |
| Fallback positioning (line 269-270) uses left margin | Update fallback to also use right margin |

## Implementation Summary

**File:** `src/ui/panels/opponent_list.rs`

1. **Line 84-92 (new())**: Change anchors and margins
   - `Edge::Left` → `Edge::Right`
   - `set_margin(Edge::Left, 20)` → `set_margin(Edge::Right, 20)`

2. **Line 207-211 (set_position)**: Update parameter name and implementation
   - `margin_left` → `margin_right`
   - Use `Edge::Right` instead of `Edge::Left`

3. **Line 223-271 (update_geometry)**: Calculate right margin
   - Use `game_width` parameter (currently unused)
   - Calculate `margin_right` from game right edge to monitor right edge
   - Update fallback to use right margin

4. **Line 349**: Change popup offset
   - `screen_x + 220` → `screen_x - 350`

5. **Line 376-400 (get_screen_coords)**: Adjust for right-side positioning
   - Return right-edge-relative coordinates for popup positioning
