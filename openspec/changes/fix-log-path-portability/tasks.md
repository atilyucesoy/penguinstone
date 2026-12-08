## 1. Replace relative log path with absolute home-based path

- [x] 1.1 In `main.rs`, replace `Path::new("logs")` and `File::create("logs/tracker.log")` with `$HOME/bglnx-tracker/logs/tracker.log`, creating the directory if needed
- [x] 1.2 Add fallback to `/home` if `$HOME` is not set (match existing pattern from `log_watcher.rs`)

## 2. Verification

- [x] 2.1 Run existing tests to ensure no regressions
- [x] 2.2 Build and verify log file appears at `~/bglnx-tracker/logs/tracker.log`
