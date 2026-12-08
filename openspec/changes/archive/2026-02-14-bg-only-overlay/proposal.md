## Why

Currently the overlay shows whenever Hearthstone.exe is running, regardless of game mode. This means the Battlegrounds tracker overlay appears in the main menu, collection manager, and during Standard/Wild/Arena games where it's not useful. Users expect the tracker to only appear when actually playing Battlegrounds.

## What Changes

- Hide overlay by default when Hearthstone starts
- Show overlay when a Battlegrounds game is detected (via `is_battlegrounds` flag or `BgPhase` entering an active state)
- Hide overlay when leaving Battlegrounds (game ends and returns to menu, or player exits BG mode)
- Maintain process detection for app lifecycle (still hide overlay completely when Hearthstone closes)

## Capabilities

### New Capabilities
- `overlay-visibility-control`: Logic for determining when to show/hide the overlay based on game mode detection, separate from process detection

### Modified Capabilities
<!-- No existing specs to modify - this is the first spec-driven change -->

## Impact

- **Code**: `src/main.rs` - UI message handling needs to incorporate BG detection into overlay visibility
- **Code**: `src/ui/overlay.rs` - `OverlayManager` may need additional state tracking
- **Events**: New `UiMessage` variants or modifications to existing visibility logic
- **User Experience**: Overlay will no longer appear during non-BG activities, reducing visual clutter
