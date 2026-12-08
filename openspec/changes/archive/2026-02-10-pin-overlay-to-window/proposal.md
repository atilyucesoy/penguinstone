## Why

The overlay currently covers the entire screen using gtk4-layer-shell anchors, but it doesn't track the Hearthstone window's actual position and geometry. On multi-monitor setups or when the game runs windowed, the overlay panels appear in the wrong location relative to the game. We need to detect the Hearthstone window's position and either pin the overlay to that window or position panels relative to the game's coordinates.

## What Changes

- Add X11/XWayland window geometry detection (Wayland doesn't expose other apps' window info, but Hearthstone runs via Wine/Proton which uses XWayland)
- Extend `WindowDetector` to report window geometry (x, y, width, height) in addition to running state
- Modify `OverlayManager` to position itself based on detected window geometry
- Add coordinate transformation helpers for game-to-screen positioning
- Poll for window position changes to handle window moves/resizes

## Capabilities

### New Capabilities
- `window-geometry`: Detect Hearthstone window position and dimensions via X11/XWayland, providing geometry updates when the window moves or resizes

### Modified Capabilities
- None (overlay system implementation will change but no spec-level requirement changes)

## Impact

**Code:**
- `src/services/window_detector.rs` - Add X11 geometry detection alongside process detection
- `src/ui/overlay.rs` - Modify OverlayManager to use geometry for positioning
- New dependency: `x11rb` crate for X11 protocol communication

**Dependencies:**
- Add `x11rb` crate for X11 window queries (works with XWayland)

**Systems:**
- Requires X11 or XWayland (Hearthstone via Wine/Proton uses XWayland even on Wayland compositors)
- Falls back to full-screen overlay if X11 unavailable

**Related Issues:**
- Addresses open-issues.md #4 "Overlay Appears on Wrong Monitor" by tracking actual game window location
