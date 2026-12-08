## Why

Currently, the opponents panel is always visible during a Battlegrounds game with no way to hide it. Users may want to temporarily hide the opponents panel to reduce screen clutter or for other reasons, similar to how they can already toggle the Hero Guide and Composition Guide panels using the control bar buttons.

## What Changes

- Add a new toggle button positioned at the top-left of the screen (near the opponents panel) that shows/hides the opponents panel
- The button should follow the same visual styling as the existing control bar toggle buttons (HG/CG)
- The opponents panel visibility state should be managed similar to the guide panels
- Button label: "OP" (for Opponents Panel) to match the abbreviated style of HG/CG

## Capabilities

### New Capabilities

- `opponents-panel-toggle`: A clickable toggle button positioned near the top-left that controls the visibility of the opponents panel. When clicked, it hides or shows the entire opponents list panel. Visual feedback indicates whether the panel is currently visible (active state) or hidden.

### Modified Capabilities

- `overlay-visibility-control`: Update to include opponent list visibility toggle. The opponent list will now have an additional visibility state controlled by user toggle, in addition to the existing game-state-based visibility rules.

## Impact

- `src/ui/panels/opponent_list.rs` - Add toggle button UI and visibility state management
- `src/main.rs` - Add polling for opponents panel toggle state and coordinate visibility
- CSS styles for the new toggle button (matching existing control bar button styling)
