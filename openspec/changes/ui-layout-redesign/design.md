## Context

The current UI implementation has several standalone layer-shell windows positioned independently:
- **Hero Picking Window** (`hero_picking_window.rs`): Top-left, 350x200px, shows during hero selection
- **Composition Guides Window** (`composition_guides.rs`): Bottom-right, 400x500px, shows during game
- **Opponent List Window** (`opponent_list.rs`): Right side, 200x300px, shows opponent hover list
- **Turn Counter Panel** (`turn_counter.rs`): Embedded in click-through overlay, top-right
- **Opponent Board Popup** (`opponent_board_popup.rs`): Dynamically positioned based on cursor

**Current theming issues:**
- CSS is defined inline in each component with duplicated color values
- No centralized theme constants - colors hardcoded: `rgba(20, 20, 30, 0.85)`, `#ffd700`, `#44ff44`, etc.
- Inconsistent styling: hero panel has 85% opacity, composition panel has 95%, opponent list has 90%
- Tier colors duplicated across 3+ files

**Current layout issues:**
- Hero guide and composition guide compete for screen space (separate positions)
- Opponent list on right side limits space for composition guide
- No way to switch between hero guide and composition guide during gameplay

## Goals / Non-Goals

**Goals:**
- Create a centralized theme system with CSS variables for consistent styling
- Implement a toggle mechanism to switch between hero guide and composition guide
- Move opponent list to left side to free up right side for the guide panel
- Add button bar next to turn tracker with "HG" (hero guide) and "CG" (composition guide) buttons
- Position opponent board screenshot at top-center of game window
- Apply unified visual theme across all components

**Non-Goals:**
- Rewriting the entire overlay architecture (will keep layer-shell approach)
- Adding new guide content or changing guide data structures
- Implementing drag-and-drop panel positioning
- Supporting multiple themes (only implementing one dark theme for now)

## Decisions

### Decision 1: Centralized Theme Module

**Choice**: Create `src/ui/theme.rs` with const CSS strings and helper functions.

**Alternatives considered**:
1. External CSS file loaded at runtime - rejected due to complexity of file path management
2. CSS variables with `var()` - GTK4 CSS has limited support for variables
3. Theme struct with methods - adds unnecessary abstraction for current needs

**Approach**:
```rust
// src/ui/theme.rs
pub mod colors {
    pub const BG_PRIMARY: &str = "rgba(20, 20, 30, 0.95)";
    pub const BG_SECONDARY: &str = "rgba(40, 40, 50, 0.6)";
    pub const TEXT_PRIMARY: &str = "#ffffff";
    pub const TEXT_SECONDARY: &str = "#cccccc";
    pub const TIER_S: &str = "#ffd700";
    // ... etc
}

pub fn global_css() -> &'static str {
    // Common CSS classes for all components
}

pub fn tier_css() -> &'static str {
    // Tier color CSS classes (reusable)
}
```

### Decision 2: Panel Toggle Architecture

**Choice**: Add state to a shared viewmodel, use the existing toggle button bar pattern.

The turn counter currently exists in the click-through overlay. We'll create a new **ControlBarWindow** as a standalone layer-shell window that contains:
- Turn counter label
- "HG" toggle button
- "CG" toggle button

This window is positioned at top-right and controls which guide panel is visible.

**State management**:
```rust
// In GameViewModel or new GuideViewModel
pub enum ActiveGuide {
    HeroGuide,
    CompositionGuide,
}

fn active_guide(&self) -> ActiveGuide;
fn set_active_guide(&mut self, guide: ActiveGuide);
```

**Behavior**:
- When HG button clicked: show hero guide panel, hide composition guide
- When CG button clicked: show composition guide panel, hide hero guide
- Both guides share the same screen position (right side)
- The "active" button is visually highlighted

### Decision 3: Layout Positions

**New positions** (all relative to game window):

| Component | Old Position | New Position |
|-----------|-------------|--------------|
| Control bar (turn + buttons) | Turn: top-right overlay | Top-right, standalone window |
| Hero Guide | Top-left | Right side (shared) |
| Composition Guide | Bottom-right | Right side (shared) |
| Opponent List | Right side | Left side |
| Opponent Screenshot | Next to cursor | Top-center of game window |

**Rationale**:
- Opponent list on left keeps it visible while reading guides on right
- Shared right-side position for guides reduces visual clutter
- Top-center screenshot provides a prominent view without obscuring the guide panel

### Decision 4: Opponent Screenshot Positioning

**Choice**: Fixed position at top-center of game window.

Current implementation already calculates top-center position in `opponent_list.rs:get_popup_position()`. This just needs to be consistently applied and potentially refined.

The popup is ~1343px wide and positioned at `game_y + 10` from top.

### Decision 5: Guide Panel Position Update

Both hero guide and composition guide windows will:
1. Share the same margin configuration (right side)
2. Use identical `update_geometry()` positioning logic
3. Only one is visible at a time based on toggle state

**Position**: Right side, vertically centered or anchored to top, with margins:
- `margin_top`: calculated from game_y
- `margin_right`: calculated from game window right edge

## Risks / Trade-offs

**[Risk] GTK4 CSS variable support** → Using const strings and string formatting instead of CSS `var()`. This means changes require recompilation, but ensures compatibility.

**[Risk] State synchronization between windows** → Both guide windows need to react to the same toggle state. Using a shared viewmodel with periodic polling (existing pattern) keeps it simple.

**[Risk] User confusion from behavior change** → Users familiar with current layout may be confused. Mitigation: Clear button labels and visual feedback on which guide is active.

**[Trade-off] Code duplication in CSS** → Even with centralized theme, some CSS will be duplicated per component due to GTK4's CSS provider model. Acceptable for maintainability.

**[Trade-off] No hero guide during recruit phase** → Currently hero guide only shows during hero selection. With toggle, users might expect to see it during gameplay. Mitigation: HG button could be disabled when hero guide has no content.

## Open Questions

1. **Should the minimized state be shared between hero guide and composition guide?** (Current: each has independent minimize state) - Propose: Keep independent, the toggle handles visibility, minimize handles compactness.

2. **What should happen to hero guide content after hero selection ends?** (Current: panel hides) - Propose: Keep showing the selected hero's guide text, just visually indicate selection is complete.

3. **Should control bar buttons show current state visually?** - Propose: Yes, highlight active button with different background color.
