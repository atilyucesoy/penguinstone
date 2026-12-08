## 1. Dependencies and Setup

- [x] 1.1 Add `xcap` crate to Cargo.toml for screen capture
- [x] 1.2 Add `image` crate to Cargo.toml for PNG saving (if not already present)
- [x] 1.3 Create `src/services/screen_capture.rs` module file
- [x] 1.4 Create `src/services/hover_detector.rs` module file
- [x] 1.5 Create `src/ui/panels/opponent_board_popup.rs` module file

## 2. Opponent Tracking in Game State

- [x] 2.1 Add `NextOpponentPlayerId` variant to `GameTag` enum in `game_tag.rs`
- [x] 2.2 Add `next_opponent_id: Option<i32>` field to `GameState`
- [x] 2.3 Add `set_next_opponent_id()` and `next_opponent_id()` methods to `GameState`
- [x] 2.4 Handle `NextOpponentPlayerId` tag changes in `main.rs` event handler
- [x] 2.5 Add unit test for next opponent tracking

## 3. Board Region Calculation

- [x] 3.1 Create `BoardRegion` struct with x, y, width, height fields
- [x] 3.2 Implement `calculate_opponent_board_region(geometry: &WindowGeometry) -> BoardRegion`
- [x] 3.3 Define reference coordinates for 1920x1080 resolution (measure in-game)
- [x] 3.4 Implement resolution scaling logic
- [x] 3.5 Add unit tests for region calculation at different resolutions

## 4. Screenshot Capture Service

- [x] 4.1 Create `ScreenCapture` struct in `screen_capture.rs`
- [x] 4.2 Implement `ScreenCapture::new()` constructor
- [x] 4.3 Implement `capture_region(x, y, width, height) -> Result<RgbaImage>`
- [x] 4.4 Implement `save_screenshot(image, path) -> Result<()>`
- [x] 4.5 Add error handling for capture failures
- [x] 4.6 Add unit tests with mock capture (if possible)

## 5. Screenshot Storage

- [x] 5.1 Create `ScreenshotStorage` struct to manage per-game screenshots
- [x] 5.2 Implement `ScreenshotStorage::new(game_id: &str)` - creates temp directory
- [x] 5.3 Implement `save_opponent_board(player_id: i32, image: RgbaImage) -> Result<PathBuf>`
- [x] 5.4 Implement `get_opponent_board_path(player_id: i32) -> Option<PathBuf>`
- [x] 5.5 Implement `cleanup()` - deletes temp directory and all screenshots
- [x] 5.6 Generate unique game IDs (timestamp-based or from log)
- [x] 5.7 Add unit tests for storage operations

## 6. Combat Phase Screenshot Trigger

- [x] 6.1 Add `UiMessage::CaptureOpponentBoard { player_id: i32 }` variant
- [x] 6.2 Send capture message when phase changes to Combat in `main.rs`
- [x] 6.3 Handle capture message in GTK event loop
- [x] 6.4 Integrate window geometry lookup for capture coordinates
- [x] 6.5 Call ScreenCapture and ScreenshotStorage to save the screenshot
- [x] 6.6 Add logging for capture success/failure

## 7. Mouse Position Query

- [x] 7.1 Add `query_pointer_position() -> Result<(i32, i32)>` to `HoverDetector`
- [x] 7.2 Use `conn.query_pointer(root)?.reply()?` to get coordinates
- [x] 7.3 Add unit test for pointer position query

## 8. Portrait Region Calculation

- [x] 8.1 Create `PortraitRegion` struct with player_id and bounds
- [x] 8.2 Implement `calculate_portrait_regions(geometry, player_ids) -> Vec<PortraitRegion>`
- [x] 8.3 Define reference coordinates for 8 opponent portraits (approximate, needs calibration)
- [x] 8.4 Implement resolution scaling for portrait regions
- [x] 8.5 Add unit tests for portrait region calculation

## 9. Hover Detection Service

- [x] 9.1 Create `HoverDetector` struct with X11 connection
- [x] 9.2 Create `HoverEvent` enum with `Enter(player_id)` and `Leave` variants
- [x] 9.3 Implement polling loop (50ms interval) that checks cursor vs portrait regions
- [x] 9.4 Track current hover state to avoid duplicate events
- [x] 9.5 Send `HoverEvent` through async channel (mpsc)
- [x] 9.6 Add start/stop methods for polling control (HoverDetectorHandle)
- [ ] 9.7 Add integration with game state (poll only during active game)

## 10. Hover Detection Integration

- [x] 10.1 Add `UiMessage::OpponentHoverEnter { player_id: i32 }` variant
- [x] 10.2 Add `UiMessage::OpponentHoverLeave` variant
- [ ] 10.3 Start hover detection when overlay is shown
- [ ] 10.4 Stop hover detection when overlay is hidden
- [ ] 10.5 Forward hover events to UI message channel

## 11. Popup Overlay Window

- [x] 11.1 Create `OpponentBoardPopup` struct in `opponent_board_popup.rs`
- [x] 11.2 Implement GTK4 window creation (NOT click-through, has input region)
- [x] 11.3 Create layout: image widget + name label + turn label
- [x] 11.4 Implement `show(player_name, screenshot_path, turn, x, y)` method
- [x] 11.5 Implement `hide()` method
- [x] 11.6 Implement `update_position(x, y)` for positioning near cursor (limited on Wayland)
- [x] 11.7 Add CSS styling for popup appearance

## 12. Popup Content Management

- [x] 12.1 Load screenshot image from path into GTK Picture widget
- [x] 12.2 Handle "No screenshot available" placeholder state
- [x] 12.3 Display opponent name from BgPlayer data
- [x] 12.4 Display turn number when screenshot was captured
- [ ] 12.5 Handle screenshot updates while popup is visible

## 13. Main Integration

- [x] 13.1 Initialize ScreenCapture service in main.rs
- [x] 13.2 Initialize ScreenshotStorage on game start
- [ ] 13.3 Initialize HoverDetector in main.rs
- [ ] 13.4 Initialize OpponentBoardPopup window
- [ ] 13.5 Wire hover events to popup show/hide
- [x] 13.6 Cleanup storage on game end
- [x] 13.7 Track screenshot capture turn for display

## 14. Testing and Polish

- [ ] 14.1 Manual test: screenshot capture at combat start
- [ ] 14.2 Manual test: hover detection accuracy
- [ ] 14.3 Manual test: popup positioning and display
- [ ] 14.4 Tune opponent board region coordinates (may need adjustment)
- [ ] 14.5 Tune portrait region coordinates (may need adjustment)
- [ ] 14.6 Run full test suite - ensure no regressions
- [ ] 14.7 Run clippy and fix warnings

## 15. Documentation

- [ ] 15.1 Update docs with new feature description
- [ ] 15.2 Document configuration options (if any)
- [ ] 15.3 Document known limitations
- [ ] 15.4 Update tasks.md with completion status
