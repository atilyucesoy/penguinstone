## Why

The Battlegrounds Tracker can parse game logs and track game state (Phase 1 complete), but has no way to display information to the user during gameplay. Players need real-time overlay information (turn counter, stats, recommendations) visible on top of Hearthstone without interrupting gameplay. This is the core value proposition of a deck tracker.

## What Changes

- Add GTK4 application framework with GtkApplication lifecycle management
- Create transparent overlay windows using gtk4-layer-shell for Wayland
- Implement click-through behavior so overlays don't capture game input
- Build a panel system for organizing UI components (turn counter, future stats panels)
- Create ViewModel infrastructure for thread-safe UI updates from log parsing thread
- Add basic CSS styling for overlay panels

## Capabilities

### New Capabilities

- `gtk4-app-shell`: GTK4 application setup with GtkApplication, main window stub, and glib async integration for bridging tokio runtime
- `overlay-window`: Transparent, click-through overlay window using gtk4-layer-shell on Wayland
- `panel-system`: Panel container system with visibility toggling, positioning, and basic CSS styling
- `turn-counter-panel`: First concrete panel showing current turn number, updating in real-time from game events
- `viewmodel-infrastructure`: Property notification pattern and glib channel bridge for cross-thread UI updates

### Modified Capabilities

<!-- No existing specs to modify -->

## Impact

- **New dependencies**: gtk4, gtk4-layer-shell, glib crates
- **Architecture change**: Main binary transitions from CLI log viewer to GTK4 application with async event loop
- **Threading model**: Log parsing continues on tokio runtime, UI updates via glib channels
- **Platform support**: Wayland only (X11 fallback deferred to Phase 7)
- **Build requirements**: System GTK4 and layer-shell development libraries required
