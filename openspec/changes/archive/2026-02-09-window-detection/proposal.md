## Why

The overlay currently displays all the time, even when Hearthstone isn't running. This wastes screen space and is confusing to users. The tracker should automatically show/hide the overlay based on whether Hearthstone is running, providing a seamless experience.

## What Changes

- Add a new service to detect if Hearthstone (running via Wine/Proton) is active
- Modify the overlay window to auto-show/hide based on Hearthstone state
- Add configuration option to disable auto-hide behavior
- Support multiple detection approaches:
  - Process detection via `/proc` (most reliable for Wine/Proton games)
  - Optional window focus detection (compositor-specific, best-effort)

## Capabilities

### New Capabilities

- `window-detection`: Detect when Hearthstone is running or focused, enabling automatic overlay visibility control. Covers process polling, window state detection, and show/hide state machine.

### Modified Capabilities

(none - this is a new feature that integrates with existing overlay without changing its core behavior)

## Impact

- **Code**: New `services/window_detector.rs` module
- **UI**: Modify `OverlayWindow` to accept visibility commands
- **Main**: Wire up window detector to overlay visibility
- **Dependencies**: May need `procfs` crate or similar for process detection
- **Config**: Add `auto_hide_overlay` boolean option
- **Platforms**: Primary support for Wine/Proton processes on Linux; X11 window detection is lower priority (Phase 7)
