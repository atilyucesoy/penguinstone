## Context

The Windows Hearthstone Deck Tracker uses memory reading (HearthMirror) to capture opponent board states during combat and display them when hovering over opponent portraits. This approach is not available on Linux because Wine/Proton memory layouts are different and HearthMirror doesn't support Linux.

However, on Linux we have:
- Full access to Hearthstone's window via XWayland (Wine creates X11 windows)
- Ability to capture screenshots of screen regions using the `xcap` crate
- Ability to query global mouse position via X11 `query_pointer()`
- Log data indicating which opponent we're about to fight (`NEXT_OPPONENT_PLAYER_ID`)

This enables a screenshot-based approach: capture the opponent board area at combat start, store it, and display it when the user hovers over opponent portraits.

**Constraints:**
- Screenshot must be captured before combat animations begin
- Opponent board position varies based on resolution - need scaling
- Hover detection must work even though main overlay is click-through
- Screenshots are ephemeral - only valid for current game

## Goals / Non-Goals

**Goals:**
- Capture opponent board screenshots at the start of each combat phase
- Store screenshots indexed by opponent player ID for the current game
- Display appropriate screenshot when hovering over opponent portraits
- Support common resolutions (1080p, 1440p, 4K)
- Clean up screenshots when game ends

**Non-Goals:**
- Capturing board during combat animations (too dynamic)
- Extracting actual minion data from screenshots (OCR/ML)
- Storing screenshots persistently across games
- Supporting native Wayland (Hearthstone uses XWayland)
- Capturing player's own board (out of scope for this feature)

## Decisions

### Decision 1: Screenshot capture library

**Choice:** Use `xcap` crate for screen capture

**Alternatives considered:**
- `ashpd` (XDG Desktop Portal) - Requires user permission dialog, disrupts gameplay
- `grim` subprocess - External dependency, less control
- Direct X11 via `x11rb` - More complex, less maintained for captures

**Rationale:** `xcap` supports region capture directly, works with XWayland, doesn't require user interaction, and is well-maintained (900+ stars).

### Decision 2: Capture timing

**Choice:** Capture at the moment `BgPhase::Combat` is detected

**Alternatives considered:**
- Capture when `NEXT_OPPONENT_PLAYER_ID` changes - Too early, still in recruit phase
- Capture after a delay - Risk missing the static board state
- Multiple captures during combat - Wastes resources, animations make it messy

**Rationale:** Combat phase detection happens when `BOARD_VISUAL_STATE=2`, which is the moment boards are displayed before animations start.

### Decision 3: Hover detection mechanism

**Choice:** Poll X11 `query_pointer()` at 50ms intervals (20Hz)

**Alternatives considered:**
- GTK motion events - Won't work, overlay is click-through
- Higher frequency polling (10ms) - Unnecessary CPU overhead
- Lower frequency polling (200ms) - Noticeable lag in UI response

**Rationale:** 50ms provides responsive feel (human reaction time ~150-250ms) without excessive polling. X11 round-trips are fast (~1ms).

### Decision 4: Popup overlay strategy

**Choice:** Create a second overlay window (non-click-through) for the popup

**Alternatives considered:**
- Reuse main overlay with input region - Complex state management
- Use GTK popover - Requires parent window with input

**Rationale:** Separate window is cleaner, can be independently shown/hidden, and doesn't affect main overlay click-through behavior.

### Decision 5: Screenshot storage location

**Choice:** `/tmp/bg-tracker/{game_id}/opponent_{player_id}.png`

**Alternatives considered:**
- XDG cache directory - Survives reboots unnecessarily
- In-memory storage - Could consume significant RAM with 7 screenshots
- Application data directory - Pollutes permanent storage

**Rationale:** Temporary storage is appropriate for ephemeral per-game data. Auto-cleaned by system on reboot if cleanup fails.

### Decision 6: Board region calculation

**Choice:** Use fixed percentages of window dimensions with reference resolution 1920x1080

**Alternatives considered:**
- Hardcoded pixel coordinates - Breaks at different resolutions
- User-configurable regions - Complex UX, error-prone
- Computer vision detection - Over-engineered for this use case

**Rationale:** Hearthstone's UI scales proportionally with resolution. Percentage-based calculation handles this automatically.

## Risks / Trade-offs

**[Risk: Screenshot timing]**
Combat transition may have brief animation before boards settle.
→ Mitigation: Capture immediately at phase change; if needed, add configurable delay (default 0ms).

**[Risk: Portrait region accuracy]**
Opponent portrait positions on the leaderboard may vary slightly by game mode or updates.
→ Mitigation: Use generous hover regions; make positions configurable via constants for easy tuning.

**[Risk: Resolution edge cases]**
Ultrawide monitors or unusual aspect ratios may break percentage calculations.
→ Mitigation: Document supported aspect ratios (16:9, 16:10); log warnings for unusual ratios.

**[Risk: Performance impact]**
Hover polling runs continuously during gameplay.
→ Mitigation: 50ms polling is negligible (<1% CPU); can be disabled via config if needed.

**[Risk: Screenshot capture fails]**
X11 connection issues or permission problems could cause capture to fail.
→ Mitigation: Log errors gracefully; show "No screenshot available" in popup instead of crashing.

**[Trade-off: Static vs dynamic information]**
Screenshots show board state at combat START, not current state during combat.
→ Acceptable because: Users typically check opponent boards during recruit phase, not mid-combat.

## Open Questions

1. **Exact opponent board region coordinates** - Need to measure in-game at different resolutions
2. **Opponent portrait positions on leaderboard** - Need to measure for hover detection regions
3. **Should popup auto-dismiss or require click?** - UX decision, lean toward auto-dismiss on hover leave
4. **Include opponent hero power in screenshot?** - Probably yes, useful context
