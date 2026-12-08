## Why

The original Hearthstone Deck Tracker on Windows shows opponent board history when hovering over opponent portraits, helping players track what opponents have built. This feature uses memory reading which is not available on Linux. However, since we can see opponent boards during combat, we can capture screenshots at combat start and display them later, providing similar functionality through a different mechanism.

## What Changes

- Add screenshot capture capability using the `xcap` crate to capture screen regions
- Track which opponent we're fighting each round via `NEXT_OPPONENT_PLAYER_ID` log tag
- Capture opponent board area at the start of each combat phase
- Store screenshots per-opponent per-game in temporary storage
- Add mouse hover detection by polling X11 cursor position
- Display opponent board screenshots in a popup when hovering over opponent portraits on the leaderboard
- Clean up screenshots when game ends

## Capabilities

### New Capabilities
- `opponent-board-capture`: Screenshot capture of opponent board region at combat start, indexed by opponent player ID
- `hover-detection`: Global mouse position polling via X11 to detect hover over game UI regions
- `opponent-board-popup`: Popup overlay showing stored opponent board screenshots on hover

### Modified Capabilities
- `overlay-visibility-control`: Popup overlay needs to NOT be click-through (unlike main overlay) so it can be dismissed

## Impact

**Dependencies:**
- New crate: `xcap` for screen capture (supports X11/XWayland)
- New crate: `image` for saving PNG files (may already be a transitive dep)

**Code:**
- `src/services/x11_geometry.rs`: Add `query_pointer()` for cursor position
- `src/core/game_tag.rs`: Add `NextOpponentPlayerId` variant
- `src/core/game_state.rs`: Track current opponent ID and opponent history
- New: `src/services/screen_capture.rs` - screenshot capture service
- New: `src/services/hover_detector.rs` - mouse position polling service
- New: `src/ui/panels/opponent_board_popup.rs` - popup display panel

**Storage:**
- Temporary storage in `/tmp/bg-tracker/{game_id}/` for screenshots
- Cleanup required on game end

**Performance:**
- Hover detection polling at 20-50Hz (50-20ms intervals)
- Screenshot capture is a one-time operation per combat (~50-100ms)
