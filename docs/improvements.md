# Improvements

Tracking enhancements and improvements to existing functionality for the Battlegrounds Tracker Linux port.

---

## Open Improvements

### 12. New Temp Folder Created on Each Restart
**Status:** OBSOLETE — closed by the log-based opponent board (Session C). The `ScreenshotStorage` temp-folder model was removed entirely; boards are log-derived now (SQLite history), so there is nothing to recover via temp folders.  
**Priority:** LOW  
**Discovered:** Feb 15 2026  
**Description:** `ScreenshotStorage` creates a new temporary folder each time the tracker starts, meaning screenshots cannot be recovered after a crash or restart.

**Current Behavior:**
- Each tracker start creates `/tmp/bg_screenshots_<timestamp>/`
- Previous screenshots are not accessible
- If tracker crashes mid-game, board history is lost

**Proposed Solutions:**
1. Use a consistent folder per game (based on game ID from log)
2. Check for existing screenshots on startup
3. Implement persistent storage outside /tmp
4. Add cleanup on normal game end, preserve on crash

**Files Affected:**
- `src/services/screen_capture.rs` - ScreenshotStorage::new()

---

### 14. Screenshot Popup Should Scale Based on Game Window Size
**Status:** REPLACED — the screenshot picture was replaced by a log-derived card-tile grid (Session C). Tile sizing is intrinsic (fixed 64px discs, 7 per row); no screenshot scaling needed. Superseded, not applicable as originally worded.  
**Priority:** LOW  
**Discovered:** Feb 15 2026  
**Description:** The screenshot popup currently uses fixed dimensions (1616x500 window, 1600x450 picture) which works for 1080p but won't adapt to different game window sizes.

**Current Behavior:**
- Popup window: 1616x500 fixed
- Picture widget: 1600x450 fixed
- Works well at 1920x1080 game resolution
- May not fit smaller resolutions or ultra-wide monitors

**Desired Behavior:**
- Popup should scale proportionally based on game window dimensions
- Screenshot should maintain aspect ratio while fitting available space
- Should work correctly at common resolutions: 720p, 1080p, 1440p, 4K

**Proposed Solution:**
1. Pass game geometry to `OpponentBoardPopup::show()` or store it in the popup struct
2. Calculate popup size as percentage of game window (e.g., 80% width)
3. Scale picture widget dynamically based on calculated size
4. Ensure screenshot maintains 1600:450 (32:9) aspect ratio

**Files Affected:**
- `src/ui/panels/opponent_board_popup.rs` - Dynamic sizing in new() and show()
- `src/ui/panels/opponent_list.rs` - Pass game geometry to popup

---

### 18. Screenshot Folder Cleanup
**Status:** OBSOLETE — closed by the log-based opponent board (Session C). Screenshot folders no longer exist; stale-temp cleanup (`cleanup_stale_folders`) was removed with `screen_capture.rs`.  
**Priority:** LOW  
**Discovered:** Feb 16 2026  
**Description:** Screenshot folders are never cleaned up. While they are in /tmp and will eventually be cleared by the system, explicit cleanup would be better hygiene.

**Current Behavior:**
- New folder created per game session: `/tmp/bg_screenshots_<timestamp>/`
- Folders accumulate over time
- System eventually clears /tmp, but no explicit cleanup by tracker

**Proposed Solution:**
1. Clean up screenshot folder on normal game end (when GameEnded is processed)
2. Keep screenshots if game ended unexpectedly (crash/disconnect) for debugging
3. Optionally: Add configurable retention period for old screenshot folders
4. Consider: Delete only on next successful game start (preserve last game for review)

**Files Affected:**
- `src/services/screen_capture.rs` - Add cleanup method to ScreenshotStorage
- `src/main.rs` - Call cleanup on GameEnded

---

### 19. Screenshot Folder Persistence Across Restarts
**Status:** OBSOLETE — superseded by the log-based opponent board (Session C). Board snapshots persist in SQLite (`opponent_boards` table) keyed by game id; no screenshot folders to persist.  
**Priority:** MEDIUM  
**Discovered:** Feb 16 2026  
**Description:** Related to Issue #12. Currently, a new screenshot folder is created per game AND per tracker restart. If the tracker crashes mid-game and is restarted, screenshots from before the crash are lost/inaccessible.

**Current Behavior:**
- Folder path: `/tmp/bg_screenshots_<timestamp>/`
- Timestamp is tracker start time, not game start time
- After crash+restart, new folder is created
- Previous screenshots cannot be associated with recovered game state

**Proposed Solution:**
1. Generate folder name based on game ID or game start time (from log)
2. On catchup, detect existing screenshot folder for current game
3. Re-associate existing screenshots with recovered opponents
4. Folder format could be: `/tmp/bg_screenshots_<game_id>/` or `/tmp/bg_screenshots_<game_start_time>/`

**Dependencies:**
- Need reliable game identifier available early in game lifecycle
- Relates to Issue #12 (consolidates the concern)

**Files Affected:**
- `src/services/screen_capture.rs` - ScreenshotStorage initialization
- `src/main.rs` - Pass game ID to screenshot storage

---

## Resolved Improvements

### ~~6. Turn Counter Stays at 0 After Overlay Recreation~~ (RESOLVED)
**Status:** FIXED  
**Priority:** HIGH  
**Discovered:** Feb 10 2026  
**Description:** Turn counter always showed "Turn: 0" after overlay recreation.

**Root Cause:**
`OverlayManager` destroy/recreate strategy created fresh panels, but `TurnCounterPanel::new()` initialized with "Turn: 0" and `update()` was never called.

**Fix Applied:**
Implemented self-updating timer pattern - panel polls viewmodel every 250ms.

---

## Notes

- Improvement numbers preserved from original tracking for cross-reference
- See `open-issues.md` for bugs
- See `features.md` for new feature requests
- Improvements enhance existing functionality rather than adding new capabilities
