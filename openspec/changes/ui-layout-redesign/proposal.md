## Why

The current overlay UI has inconsistent theming across components (hero guide, composition guide, opponent list, turn tracker all use different styling) making the application look unprofessional. Additionally, the layout is suboptimal - the hero guide and composition guide compete for right-side screen real estate when only one should be visible at a time, and the opponent list on the right side limits space for the composition/hero panels.

## What Changes

- **Unified Theme System**: Create a centralized CSS theme with consistent colors, borders, backgrounds, and typography across all overlay components
- **New Top-Right Button Bar**: Add "Hero Guide" (hg) and "Composition Guide" (cg) toggle buttons next to the turn tracker
- **Panel Toggle Logic**: Hero guide and composition guide now occupy the same space and replace each other based on button selection (only one visible at a time)
- **Move Opponent List to Left Side**: Reposition opponent list panel from right side to left side, keeping it collapsible with minimize/restore functionality
- **Opponent Screenshot at Top Center**: Position opponent board screenshot popup at top-center of the screen when hovering
- **Visual Theme Overhaul**: Apply consistent dark theme with matching borders, backgrounds, and accent colors to all panels

## Capabilities

### New Capabilities
- `ui-theme`: Centralized CSS theme system with variables for colors, borders, backgrounds, and typography used by all overlay components
- `panel-toggle`: Toggle mechanism for switching between hero guide and composition guide in the same screen area

### Modified Capabilities
- `overlay-visibility-control`: Opponent list moves from right side to left side; add button bar next to turn tracker
- `hero-picking-panel`: Panel now shares space with composition guide on right side and can be toggled via button bar; renamed to "Hero Guide" in UI
- `opponent-board-popup`: Screenshot popup now positioned at top-center of screen instead of next to opponent list

## Impact

**Affected Code:**
- `src/ui/panels/` - All panel components need theme CSS refactoring
- `src/ui/overlay.rs` - Layout changes for new panel positions
- `src/ui/panel.rs` - May need updates for new positioning logic
- `src/ui/viewmodel.rs` - Add toggle state for hero guide vs composition guide visibility
- New `src/ui/theme.rs` - Centralized theme CSS constants/functions
- `src/main.rs` - Wire up new toggle button events and state management

**User-Facing Changes:**
- Opponent list now on left side (more room for right-side panels)
- Buttons to switch between hero guide and composition guide
- All panels have consistent visual styling
- Opponent screenshot appears at top-center when hovering
