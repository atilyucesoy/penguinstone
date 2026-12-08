## 1. Dependencies and Setup

- [x] 1.1 Add `x11rb` crate to Cargo.toml with required features
- [x] 1.2 Create `src/services/x11_geometry.rs` module for X11 window detection
- [x] 1.3 Export new module in `src/services/mod.rs`

## 2. X11 Window Detection

- [x] 2.1 Implement X11 connection establishment with error handling
- [x] 2.2 Implement window tree traversal to find Hearthstone window
- [x] 2.3 Implement WM_CLASS and WM_NAME property reading
- [x] 2.4 Implement geometry query for found window (x, y, width, height)
- [x] 2.5 Add unit tests for window detection logic

## 3. Geometry Events

- [x] 3.1 Define `WindowGeometry` struct (x, y, width, height)
- [x] 3.2 Define `WindowGeometryEvent` enum (GeometryChanged, GeometryLost)
- [x] 3.3 Extend `WindowDetector` to track geometry alongside running state
- [x] 3.4 Implement geometry change detection (emit only when changed)
- [x] 3.5 Add unit tests for geometry event emission

## 4. Overlay Positioning

- [x] 4.1 Modify `OverlayManager` to accept optional geometry
- [x] 4.2 Implement positioned window creation (margins instead of anchors)
- [x] 4.3 Implement `update_geometry()` method for live repositioning
- [x] 4.4 Add fallback to full-screen mode when geometry is None

## 5. Integration

- [x] 5.1 Update `main.rs` to handle `WindowGeometryEvent`
- [x] 5.2 Wire geometry events to `OverlayManager::update_geometry()`
- [x] 5.3 Add logging for geometry detection and updates
- [x] 5.4 Handle graceful fallback when X11 unavailable

## 6. Testing and Documentation

- [x] 6.1 Manual test: Overlay positions correctly over windowed Hearthstone
- [x] 6.2 Manual test: Overlay follows window when moved
- [x] 6.3 Manual test: Multi-monitor positioning works correctly
- [x] 6.4 Manual test: Fallback works when X11 unavailable (graceful fallback implemented)
- [x] 6.5 Update docs with window geometry feature
- [x] 6.6 Run rust-skills code review
