# Feature Requests

Tracking new features to be implemented for the Battlegrounds Tracker Linux port.

---

## Planned Features

### 9. Card Hover Preview in Guide Text
**Status:** Parked for Later  
**Priority:** LOW  
**Discovered:** Feb 13 2026  
**Description:** Hero guide text contains card references in format `[[Card Name||DBF_ID]]` (e.g., `[[Leeroy the Reckless||90425]]`). These should be visually distinguished and show a card image preview on hover.

**Current Behavior:**
- Card references shown as raw text including the markup syntax
- No visual indication that text refers to a card

**Desired Behavior:**
- Parse `[[Card Name||DBF_ID]]` syntax in guide text
- Display card name with visual highlight (underline, different color)
- On hover: show card image tooltip/popup
- Card images could be fetched from HearthstoneJSON or HSReplay CDN

**Implementation Notes:**
- Will need GTK4 markup or custom widget for inline card references
- Card image caching to avoid repeated fetches
- May need to use `GtkPopover` or similar for hover preview
- Consider touch/click alternative for accessibility

**Decision:** TBD - implement after core hero picker functionality is stable

---

### ~~17. Screenshot Timing - Multiple Screenshots with Board Detection~~ (OBSOLETE)
**Status:** OBSOLETE — superseded by the log-based opponent board (Session C, 2026). Screenshots are no longer captured or displayed; the popup shows log-derived board snapshots with exact stats, so "transition frame" selection is not applicable.  
**Priority:** LOW  
**Discovered:** Feb 16 2026  
**Description:** Sometimes screenshots are taken too early, before minions are fully visible on the board. A more robust approach would capture multiple screenshots and use board detection to select the best one.

**Current Behavior:**
- Single screenshot taken at combat phase detection
- Sometimes captures transition state before minions are rendered
- No validation that the screenshot actually contains useful information

**Proposed Solution:**
1. Take multiple screenshots (e.g., 3) in rapid succession at combat phase start
2. Implement ellipse/shape detection algorithm to identify minion presence on board
3. Select the screenshot with the most detected minions/ellipses
4. Discard screenshots that appear to be transition frames

**Technical Considerations:**
- Could use image processing library (e.g., `imageproc` crate) for shape detection
- Minions appear as ellipse/oval shapes in the board area
- May need to define board region coordinates for detection
- Performance impact of running detection on multiple images

**Files Affected:**
- `src/services/screen_capture.rs` - Multiple capture + selection logic
- New module for board detection algorithm

---

## Resolved/Implemented Features

### 4. Bob's Buddy Combat Sim — Win Chances Panel (IMPLEMENTED)
**Status:** IMPLEMENTED (Sep 2026, Sessions FIX–ACC2)
**Priority:** HIGH

Live combat win/tie/loss odds in a bottom-right overlay panel during the
Battlegrounds combat phase. Uses Firestone's open-source simulator
(`@firestone-hs/simulate-bgs-battle`, version pinned) as a persistent Node.js
sidecar (`sidecar/`, JSON-lines over stdio, worker pool, lazily started,
owned by `src/services/simulator.rs`); a log→`BgsBattleInfo` mapper
(`src/services/sim_mapper.rs`) feeds boards, keywords, enchantments (with
attached-stat merge), trinkets + `globalInfo` counters, excludes dead
minions and rejects unknown cardIds.

- Odds panel: W/T/L % + proportional color bar, dimmed during the shop
  phase, minimize/restore; `>99%` / `<1%` honesty rule for extreme results.
- **Mid-combat reruns:** debounced re-simulation (2 s debounce, max 4 per
  combat, config switch `mid_combat_reruns`, default ON) inside the
  watched-combat window so in-combat scaling updates the odds.
- Measured accuracy 14/16 predicted-vs-actual with reruns (baseline 1/16);
  remaining gaps in `tech-debt.md`.

**Deliberate sim-input exclusions:** hero powers, quests/anomalies,
`validTribes`.

---

### 7. Opponent Board History Popup (IMPLEMENTED, log-based)
**Status:** IMPLEMENTED (Session C + fixes, Sep 2026) — **no memory reading needed**

Popup showing the opponent's last board as log-derived card tiles (exact
stats, circular card-art crops via HearthstoneJSON `CardArtService` cached in
`~/.cache/battlegrounds-tracker/art/`, stat gems, keyword pips, staleness
label "Turn N (last seen)"). The `OpponentBoards` service
(`src/services/opponent_board/`) stores per-player snapshots in a SQLite
history and captures them during catchup (deferred retries + final pass)
when tracking starts mid-game. Dead opponents resolve to their original hero
with a "Ghost (eliminated)" badge. This replaced the screenshot pipeline
entirely (screen capture removed).

---

### ~~18. Composition Guides Panel~~ (IMPLEMENTED)
**Status:** IMPLEMENTED (Feb 20 2026)  
**Priority:** MEDIUM  
**Description:** Display strategic guides for endgame compositions (Murlocs, Mechs, Dragons, etc.) fetched from HSReplay's public API.

**Implementation:**
- Fetches guides from `https://hsreplay.net/api/v1/battlegrounds/comp_guides/` at app startup
- Displays ~25 composition guides grouped by tier (S/A/B/C/D)
- Tier badge color coding matches hero picker (S=gold, A=green, B=blue, C=orange, D=red)
- Expandable rows showing summary, how to play, when to commit, and common enablers
- Card references in guide text (format `[[Card Name||DBF_ID]]`) are stripped to show just card names
- Panel positioned at bottom-right, auto-shows when guides load successfully
- Panel hidden when no BG game is active (inherits from overlay visibility)
- **Minimize/Restore:** Panel can be minimized to a small restore button at bottom-right; click to restore full panel

**Files:**
- `src/ui/composition_viewmodel.rs` - ViewModel for state management
- `src/ui/panels/composition_guides.rs` - GTK4 panel implementation
- `src/services/api/hsreplay.rs` - API client methods and data structures

**Limitation:** No keyboard shortcut to toggle panel yet (overlay uses `KeyboardMode::None` to avoid capturing game input)

---

### ~~5. Show Overlay Only in Battlegrounds Mode~~ (RESOLVED)
**Status:** FIXED (Verified Feb 14 2026)  
**Priority:** MEDIUM  
**Description:** Previously the overlay showed whenever the Hearthstone.exe process was running, including main menu and non-BG game modes.

**Fix Applied:**
Implemented two-flag visibility control - overlay only shows when BOTH `hs_running` AND `bg_active` are true.

---

## Future Implementation Phases

From roadmap.md - high-level features planned:
- Phase 1: Log parsing + basic game state (COMPLETE)
- Phase 2: GTK4 overlays with gtk4-layer-shell (COMPLETE)
- Phase 3: HSReplay API integration
- Phase 4: Session tracking
- Phase 5-6: Bob's Buddy combat simulator (IMPLEMENTED — Firestone simulator sidecar + log-based opponent board popup; see items 4 and 7 above)
- Phase 7: Polish and advanced features

---

## Notes

- Feature numbers preserved from original tracking for cross-reference
- See `open-issues.md` for bugs
- See `improvements.md` for enhancements to existing functionality
