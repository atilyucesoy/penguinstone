# Open Issues (Bugs)

Tracking bugs and issues requiring investigation for the Battlegrounds Tracker Linux port.

---

## Active Bugs

### 19. Auto-discover native Bottles install paths
**Status:** Open  
**Priority:** LOW  
**Discovered:** Apr 16 2026  
**Description:** The auto-discovery scans Flatpak Bottles (`~/.var/app/com.usebottles.bottles/data/bottles/bottles/*/`) and Steam/Proton (`~/.local/share/Steam/steamapps/compatdata/*/`), but not native Bottles installed via system packages (`~/.local/share/bottles/bottles/*/`).  
**Workaround:** Set `HEARTHSTONE_LOG` env var to the Hearthstone Logs directory.  
**Fix:** Add `~/.local/share/bottles/bottles/*/drive_c/Program Files (x86)/Hearthstone/Logs` to `discover_logs_directories()`.

---

## Resolved Bugs

### ~~3. Available Races Detection~~ (CLOSED)
**Status:** Closed - No longer reproducible  
**Priority:** MEDIUM  
**Closed:** Feb 21 2026  
**Description:** `BattlegroundsUtils.GetAvailableRaces()` in HDT requires memory reading which is not portable to Linux.  
**Resolution:** User reports issue is no longer observed. Will revisit if needed during Phase 5 (Combat Simulator).

---

### ~~4. Overlay Appears on Wrong Monitor (Multi-Monitor)~~ (CLOSED)
**Status:** Closed - No longer reproducible  
**Priority:** LOW  
**Closed:** Feb 21 2026  
**Description:** On multi-monitor setups, the overlay sometimes appeared on the secondary monitor instead of the primary/game monitor.  
**Resolution:** User reports issue is no longer observed. Will revisit if reported again.

---

### ~~1. Overlay Show/Hide Bug with gtk4-layer-shell~~ (RESOLVED)
**Status:** FIXED  
**Priority:** HIGH  
**Description:** The overlay window failed to reliably show/hide when Hearthstone starts/stops.

**Original Symptom:**
- Overlay shows on first Hearthstone start
- Overlay hides when Hearthstone stops
- Overlay shows on second Hearthstone start
- Overlay hides when Hearthstone stops again
- Overlay **failed to show** on third+ Hearthstone start

**Root Cause:**
GTK4 with gtk4-layer-shell has known issues when using `set_visible(true/false)` to toggle layer-shell window visibility. After hiding and showing multiple times, the Wayland surface fails to properly reappear.

**Fix Applied (Feb 09 2026):**
Implemented **destroy and recreate** strategy instead of toggling visibility.

---

### ~~2. Turn Counter Off-By-One Bug~~ (RESOLVED)
**Status:** FIXED  
**Description:** Turn counter was showing incorrect turn number (Turn 0 in first shop instead of Turn 1).

**Root Causes Found:**
1. `parse_value()` didn't handle STEP string values like `BEGIN_MULLIGAN` and `MAIN_READY`
2. Turn increment logic was triggering in multiple places causing double-increments

**Fix Applied:**
Added all STEP enum values to `parse_value()`, simplified turn logic.

---

### ~~7. Turn Counter One Turn Ahead~~ (NOT A BUG)
**Status:** Closed - Not reproducible  
**Description:** Initially reported as turn counter showing one turn ahead of actual game.
**Resolution:** Caused by server/client sync issue during a reconnect scenario, not a tracker bug.

---

### ~~8. Tracker Fails to Recover After Server Reconnect~~ (NOT A BUG)
**Status:** Closed - Expected behavior during server issues  
**Description:** Tracker showed "Turn: 0" after server crash and reconnect.
**Resolution:** Log file state was corrupted due to server issues, not a tracker bug.

---

### ~~10. Hero Picker and Opponent List Panel Overlap~~ (RESOLVED)
**Status:** FIXED  
**Priority:** MEDIUM  
**Discovered:** Feb 15 2026  
**Description:** At game start, the Hero Picker panel and Opponent List panel both appeared in the same area.
**Fix:** Moved opponent list to right side, changed layer-shell anchors.

---

### ~~11. Screenshots Captured but Popup Shows "No Screenshot Available"~~ (RESOLVED)
**Status:** FIXED  
**Priority:** HIGH  
**Discovered:** Feb 15 2026  
**Description:** Screenshots being saved but popup displayed "No screenshot available".
**Root Cause:** Player ID mismatch between screenshot capture and opponent list lookup.
**Update (Session C):** The entire screenshot pipeline (screen capture, 4 s timer, temp-folder storage) was REMOVED and replaced by log-derived board snapshots; no screenshot issues can recur.


---

### ~~13. Overlay Vanished After Some Time~~ (RESOLVED - Final Fix)
**Status:** FIXED  
**Priority:** MEDIUM  
**Discovered:** Feb 15 2026  
**Updated Fix:** Feb 17 2026  
**Description:** Overlay (turn counter, opponent list) vanished during gameplay.

**Original Root Cause:** False positive game-end detection from early leaderboard shuffling.

**Root Cause Analysis (Feb 17 2026):**
Multiple issues combined caused the overlay to hide mid-game:
1. `PlayerLeaderboardPlace=5-8` was incorrectly treated as elimination, but these positions just mean lower leaderboard ranking during the game, NOT actual elimination
2. `PlayerLeaderboardPlace=1` was treated as a win, but being ranked 1st mid-game doesn't mean victory
3. The tracker used leaderboard position to determine game end, which is unreliable

**Final Fix (Health-Based Detection):**
Changed game end detection to use health instead of leaderboard position:

1. **Win detection:** Player wins when they're in 1st place AND 7 other players have `effective_health <= 0` (truly dead)
2. **Loss detection:** Player is eliminated when their own `effective_health <= 0` (via damage tag)
3. **New method:** Added `truly_eliminated_players_count()` that counts players with health <= 0

This properly matches Battlegrounds game logic where elimination happens when health reaches 0, not based on leaderboard ranking.

**Files Modified:**
- `src/core/game_state.rs`: Added `truly_eliminated_players_count()` method
- `src/controller.rs`: 
  - Updated `handle_leaderboard_place()` to only trigger GameOver for wins with 7 truly eliminated opponents
  - Updated `handle_damage_tag()` to detect when local player's health drops to 0 (elimination)

---

### ~~15. Opponent List Shows Duplicate Entries~~ (RESOLVED)
**Status:** FIXED  
**Priority:** HIGH  
**Discovered:** Feb 15 2026  
**Description:** Same player appearing multiple times in opponent list (up to 16 entries).
**Root Cause:** Player data from two sources not being properly merged.

---

### ~~16. Hero Names Not Resolving Correctly - "Player X" Issue~~ (RESOLVED)
**Status:** FIXED  
**Priority:** MEDIUM  
**Discovered:** Feb 16 2026  
**Fixed:** Feb 16 2026  
**Description:** Hero names in the opponent list showed as "Player X" (where X could be any internal ID like 7, 13, 15) instead of actual hero names like "Captain Hooktusk" or "Sir Finley Mrrgglton".

**Root Cause:**
- `LogEvent::Player` creates players with `name="Player {internal_id}"` as a placeholder
- The internal player IDs in BG games can be any number (7, 13, 15, etc.), not just 1-8
- When heroes were linked to existing players, the name wasn't being updated from the placeholder
- The `PLAYER_ID` tag fixes the player_number (e.g., 13→7) but didn't update the name

**Fix Applied:**
1. In `handle_full_entity()`: When linking a hero to an existing player, now checks if name is a "Player N" placeholder and updates it to the resolved hero name
2. In `handle_player_id_tag()`: Added fallback that also resolves hero name if it's still a placeholder after fixing the player_number

---

### ~~17. Session Tracker Stops After 1 Game~~ (RESOLVED)
**Status:** FIXED  
**Priority:** HIGH  
**Discovered:** Feb 20 2026  
**Description:** Session tracking stopped working after the first game. The session panel showed only 1 game even after playing multiple games.

**Root Cause:**
When Hearthstone restarts, it creates a new session log folder (e.g., `Hearthstone_2026_02_20_17_58_43`), but the tracker continued watching the old log file from the previous session. New games are written to the new folder, so the tracker missed them completely.

**Fix Applied:**
Implemented session folder rotation detection in the log watcher:
1. `LogWatcher` now tracks the base Logs directory (parent of session folders)
2. Added periodic check (every 5 seconds) for newer session folders
3. When a newer session folder with a `Power.log` is detected, the watcher automatically switches to monitoring the new file
4. Added unit tests for rotation detection logic

**Files Modified:**
- `src/services/log_watcher.rs`:
  - Added `logs_base_dir` field to track Logs directory for rotation detection
  - Refactored `watch_task()` into outer loop + `watch_single_file()` inner function
  - Added `check_for_session_rotation()` function to detect newer session folders
  - Added `SESSION_ROTATION_CHECK_INTERVAL_SECS` constant (5 seconds)
  - Added 5 new unit tests for rotation detection

---

### ~~18. Session Stats Counter Stuck at 1 Game~~ (RESOLVED)
**Status:** FIXED  
**Priority:** HIGH  
**Discovered:** Feb 20 2026  
**Description:** Session stats overlay shows "games: 1" even after completing multiple games in a session. The game counter never incremented past 1.

**Root Cause:**
The tracker was missing the authoritative `PLAYSTATE` tag that Hearthstone uses to signal game end. When a Battlegrounds game ends, Hearthstone sets `PLAYSTATE=WON` (4) or `PLAYSTATE=LOST` (5) on the player entity. The tracker was only detecting game end through:
1. Win detection: Player in 1st place with 7 eliminated opponents (required accurate health tracking)
2. Loss detection: Player's health dropping to 0 (damage events may not always fire correctly)

Evidence from Power.log showed:
```
TAG_CHANGE Entity=moandip#2455 tag=PLAYSTATE value=LOST
TAG_CHANGE Entity=Thomas Pfister tag=PLAYSTATE value=WON
```

But this tag was completely unhandled by the tracker.

**Fix Applied:**
Added `PLAYSTATE` tag detection as the primary game end signal:
1. Added `PlayState` variant to `GameTag` enum with string name "PLAYSTATE" and numeric ID 17
2. Added `handle_playstate_tag()` handler in `controller.rs`
3. When local player's PLAYSTATE becomes WON (4), LOST (5), TIED (6), or CONCEDED (8), the game ends
4. Added 5 comprehensive tests for PlayState detection

**PlayState Values:**
- 1 = PLAYING (game in progress)
- 2 = LOSING (low health warning)
- 4 = WON (victory)
- 5 = LOST (eliminated)
- 6 = TIED (rare)
- 7 = DISCONNECTED
- 8 = CONCEDED

**Files Modified:**
- `src/core/game_tag.rs`: Added `PlayState` enum variant, string mapping, and numeric ID
- `src/controller.rs`: Added `handle_playstate_tag()` handler and 5 new unit tests

---

## Notes

- Bug numbers are preserved from original tracking for cross-reference
- See `features.md` for feature requests
- See `improvements.md` for enhancement ideas
