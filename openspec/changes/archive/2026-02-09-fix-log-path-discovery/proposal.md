## Why

The tracker's default log path points to a static file path that doesn't exist. Hearthstone creates a new timestamped folder for each game session (e.g., `Hearthstone_2026_02_09_13_00_03/`), and the tracker needs to find the most recent one containing `Power.log`.

## What Changes

- Update `LogWatcher::default_log_path()` to discover the newest log session folder
- Scan the Logs directory for `Hearthstone_*` folders sorted by modification time
- Return path to `Power.log` in the most recent folder
- Support both Bottles and Steam/Proton installation paths
- Fall back gracefully if no log folders exist yet

## Capabilities

### New Capabilities
- `log-discovery`: Automatic discovery of the latest Hearthstone log session folder. Scans known installation paths (Bottles, Steam/Proton) for `Hearthstone_*` folders and returns the newest one.

### Modified Capabilities
<!-- No existing specs to modify -->

## Impact

- `src/services/log_watcher.rs` - Update `default_log_path()` function
- No breaking changes - API remains the same (returns `PathBuf`)
- Users can still override with command-line argument
