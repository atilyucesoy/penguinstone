## Why

The tracker's own log file (`tracker.log`) is written to a relative `logs/` path, which resolves to whatever the current working directory is at launch time. When distributed as an AppImage, this makes log location unpredictable and can litter arbitrary directories. The Hearthstone log path, config, and screenshots all use proper dynamic resolution already -- the tracker log is the last remaining portability issue.

## What Changes

- Replace the relative `logs/tracker.log` path with `~/bglnx-tracker/logs/tracker.log`
- Create the `~/bglnx-tracker/logs/` directory on startup if it doesn't exist
- Remove the old relative `logs/` directory creation logic

## Capabilities

### New Capabilities

_None_ -- this is a fix to existing logging initialization, not a new capability.

### Modified Capabilities

- `config-persistence`: The log file path resolution is part of the application's file layout strategy. While config itself doesn't change, the broader "where does the app put its files" contract is updated -- logs now go to `~/bglnx-tracker/logs/` instead of a relative path.

## Impact

- **Code**: `main.rs` logging initialization (~lines 52-57)
- **Behavior**: Log files move from `./logs/tracker.log` to `~/bglnx-tracker/logs/tracker.log`
- **AppImage**: Logs will now reliably appear in the same place regardless of launch directory
- **Dependencies**: None -- uses `std::env::var("HOME")` which is already used elsewhere
