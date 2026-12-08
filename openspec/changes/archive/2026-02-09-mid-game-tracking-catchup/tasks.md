## 1. Log Backtracking

- [x] 1.1 Add `find_latest_game_position()` function to `log_watcher.rs` that scans backward from EOF
- [x] 1.2 Implement 64KB chunked backward reading with CREATE_GAME pattern matching
- [x] 1.3 Handle CREATE_GAME markers spanning chunk boundaries
- [x] 1.4 Add unit tests for backtracking with various log scenarios

## 2. State Reconstruction

- [x] 2.1 Modify `watch_task()` to call catchup logic before entering tail loop
- [x] 2.2 Add `read_from_position()` helper to read all lines from a given byte offset to EOF
- [x] 2.3 Process historical events through existing LogParser → GameState pipeline
- [x] 2.4 Add integration test with fixture log file to verify state reconstruction

## 3. UI Sync

- [x] 3.1 Add `UiMessage::CatchupComplete { turn: u32, is_game_active: bool }` variant
- [x] 3.2 Update `GameViewModel::handle_message()` to process CatchupComplete
- [x] 3.3 Send CatchupComplete after all historical events processed, before tail mode
- [x] 3.4 Handle edge case: empty log file or no CREATE_GAME found

## 4. Testing & Verification

- [x] 4.1 Create test fixture files with realistic game log data
- [x] 4.2 Add test: catchup finds correct turn count mid-game
- [x] 4.3 Add test: catchup identifies correct phase (Recruit/Combat)
- [x] 4.4 Add test: seamless transition from catchup to live updates
- [x] 4.5 Performance test: catchup completes in <1s for 10MB log file
