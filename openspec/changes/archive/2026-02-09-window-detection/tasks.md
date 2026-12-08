## 1. Setup

- [x] 1.1 Add WindowDetectorState enum (Running/Stopped) to services module
- [x] 1.2 Add WindowDetectorMessage to UiMessage enum

## 2. WindowDetector Service

- [x] 2.1 Create `services/window_detector.rs` with WindowDetector struct
- [x] 2.2 Implement `is_hearthstone_running()` function that scans /proc/*/cmdline
- [x] 2.3 Implement `watch()` async method that returns channel receiver
- [x] 2.4 Add polling loop with 2-second interval
- [x] 2.5 Emit state change events only when state transitions

## 3. UI Integration

- [x] 3.1 Add visibility control methods to OverlayWindow (`show()`, `hide()`)
- [x] 3.2 Start overlay in hidden state
- [x] 3.3 Handle WindowDetectorMessage in main glib event loop
- [x] 3.4 Show/hide overlay based on HearthstoneRunning/HearthstoneStopped events

## 4. Main Integration

- [x] 4.1 Spawn WindowDetector on tokio runtime thread
- [x] 4.2 Forward window detector events to UI via existing channel
- [x] 4.3 Ensure proper shutdown of WindowDetector on app exit

## 5. Testing

- [x] 5.1 Unit test: is_hearthstone_running() returns true when mock cmdline contains Hearthstone.exe
- [x] 5.2 Unit test: is_hearthstone_running() returns false when no matching process
- [x] 5.3 Unit test: state change events only emitted on transition
- [ ] 5.4 Integration test: manual verification with actual Hearthstone start/stop

## 6. Documentation

- [x] 6.1 Update docs/implementation/ with window detection module description
- [x] 6.2 Update tasks.md with Phase 2.5 completion status
