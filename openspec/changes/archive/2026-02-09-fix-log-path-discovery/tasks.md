## 1. Implement Log Discovery

- [x] 1.1 Add `find_newest_log_folder()` function to scan for `Hearthstone_*` folders
- [x] 1.2 Add `get_logs_base_paths()` function returning list of known installation paths
- [x] 1.3 Update `default_log_path()` to use discovery logic instead of hardcoded path

## 2. Testing

- [x] 2.1 Add unit test for `find_newest_log_folder()` with multiple folders
- [x] 2.2 Add unit test for fallback when no session folders exist
- [x] 2.3 Manual test: run tracker without CLI argument and verify it finds the correct log

## 3. Cleanup

- [x] 3.1 Run `cargo clippy` and fix any warnings
- [x] 3.2 Update project tasks.md with completion notes
- [x] 3.3 Commit and push changes

## Completion Notes

All tasks completed on 2026-02-09. The log path discovery implementation:
- Found 6 session folders in Bottles installation
- Correctly selected newest folder: `Hearthstone_2026_02_09_13_00_03`
- All 35 unit tests pass
- Clippy clean
