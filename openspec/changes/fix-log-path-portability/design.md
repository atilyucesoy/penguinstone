## Context

The tracker log is initialized in `main.rs:52-57` using a relative path `logs/tracker.log`. All other file outputs (config via `directories` crate/XDG, screenshots via `std::env::temp_dir()`, Hearthstone log discovery via `$HOME`) already use proper absolute paths. The tracker log is the only remaining path that depends on CWD, which breaks when distributed as an AppImage.

## Goals / Non-Goals

**Goals:**
- Log files written to a predictable, absolute path: `~/bglnx-tracker/logs/tracker.log`
- Works regardless of the current working directory at launch
- Directory created automatically if it doesn't exist

**Non-Goals:**
- Making the log path configurable via CLI or config file (can pass Power.log path as arg, but tracker log location is fixed)
- Using XDG directories for logs (user requested `~/bglnx-tracker/` specifically)
- Changing log rotation or retention behavior

## Decisions

### 1. Use `~/bglnx-tracker/logs/` as the log directory

**Rationale:** User preference for a simple, visible directory in the home folder rather than buried in XDG state dirs. The `$HOME` env var is already used throughout the codebase (`log_watcher.rs`, config fallback) so this is consistent.

**Alternative considered:** `$XDG_STATE_HOME/battlegrounds-tracker/logs/` -- more "correct" per FreeDesktop spec but less discoverable for users sharing/debugging.

### 2. Resolve path at startup via `$HOME`

**Rationale:** Same pattern as `LogWatcher::default_log_path()` and `LogWatcher::get_logs_base_paths()`. No new dependencies needed. Falls back to `/home` if `$HOME` is unset (matching existing fallback pattern).

## Risks / Trade-offs

- **[Risk] `$HOME` not set** → Falls back to `/home/bglnx-tracker/logs/` which will likely fail on permission. This matches existing behavior for Hearthstone log discovery -- acceptable since `$HOME` is always set in practice on Linux desktop systems.
- **[Trade-off] Not XDG-compliant for logs** → Acceptable per user preference. Logs are more of a debugging aid than a system-managed resource.
