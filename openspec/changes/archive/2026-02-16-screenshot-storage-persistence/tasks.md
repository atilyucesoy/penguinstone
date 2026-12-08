## 1. Game ID from Log Timestamp

- [x] 1.1 Add `parse_game_id_from_log_timestamp(log_line: &str, date: &str) -> Option<String>` to screen_capture.rs
- [x] 1.2 Parse game_id in main.rs when CREATE_GAME detected in raw log line
- [x] 1.3 Pass game_id through UiMessage::GameStarted { game_id } to UI layer
- [x] 1.4 Unit test timestamp parsing with various log line formats

## 2. Screenshot Storage Refactoring

- [x] 2.1 Refactor `ScreenshotStorage::new()` to check for existing folder and recover screenshots
- [x] 2.2 Add recovery logic to scan existing folder for `opponent_*.png` files
- [x] 2.3 Populate `capture_turns` map from recovered screenshots (default turn to 0 for recovered)
- [x] 2.4 Remove automatic cleanup from `Drop` implementation
- [x] 2.5 Keep `cleanup()` method for explicit cleanup calls
- [x] 2.6 Unit tests for folder recovery with existing screenshots
- [x] 2.7 Unit tests for folder creation when no existing folder

## 3. Stale Folder Cleanup

- [x] 3.1 Add `ScreenshotStorage::cleanup_stale_folders(max_age_hours: u64)` static method
- [x] 3.2 Implement scanning `/tmp/battlegrounds-tracker/screenshots/` for old folders
- [x] 3.3 Delete folders with modification time > max_age_hours
- [x] 3.4 Unit test stale cleanup with mock folders

## 4. Main Integration

- [x] 4.1 Parse game ID timestamp when receiving CREATE_GAME in main.rs
- [x] 4.2 Pass game ID to `ScreenshotStorage::new()` on `GameStarted`
- [x] 4.3 Handle `CatchupComplete` - uses generate_game_id() as fallback when no pending_game_id
- [x] 4.4 Call explicit `screenshot_storage.cleanup()` on `GameEnded`
- [x] 4.5 Call `ScreenshotStorage::cleanup_stale_folders(24)` at tracker startup

## 5. Testing and Verification

- [ ] 5.1 Manual test: Start tracker mid-game, verify screenshot recovery works
- [ ] 5.2 Manual test: Crash/restart tracker, verify screenshots persist
- [ ] 5.3 Manual test: Normal game end, verify screenshots cleaned up
- [ ] 5.4 Verify stale folders cleaned up after 24 hours (can use test with short timeout)
