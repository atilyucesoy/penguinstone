## Context

The overlay currently uses a two-layer visibility system:
1. **Process detection** (`WindowDetector`): Detects when Hearthstone.exe is running via `/proc` scanning
2. **Geometry tracking** (`X11Geometry`): Tracks the Hearthstone window position for overlay placement

When `HearthstoneRunning` is received, the overlay shows immediately. This means the overlay appears in the main menu, collection manager, and non-BG game modes.

The existing `GameState` already tracks:
- `is_battlegrounds: bool` - Set when BG-specific content is detected in logs
- `BgPhase` enum - Tracks HeroSelection, Recruit, Combat, GameOver phases
- `GameStarted` / `GameEnded` messages are already sent via `UiMessage`

## Goals / Non-Goals

**Goals:**
- Show overlay only during Battlegrounds gameplay (hero selection through game end)
- Hide overlay when returning to menu after a BG game
- Maintain current behavior of hiding overlay when Hearthstone closes entirely
- Clean, maintainable state machine for visibility logic

**Non-Goals:**
- Detecting BG mode entry from menu before a game starts (would require additional log parsing)
- Per-panel visibility control (all panels show/hide together)
- User configuration for this behavior (always BG-only)

## Decisions

### Decision 1: Use existing GameStarted/GameEnded messages for visibility control

**Rationale:** The `is_battlegrounds` flag and `BgPhase` state already exist. `GameStarted` is sent when a BG game begins (after `is_battlegrounds` is set), and `GameEnded` is sent when the game concludes. These are the natural trigger points.

**Alternatives considered:**
- Track `BgPhase` changes directly → More complex, GameStarted/GameEnded already encapsulates this
- Add new `BattlegroundsModeEntered` message → Unnecessary, GameStarted serves this purpose for BG games

### Decision 2: Two-stage visibility: process detection + BG game detection

**Rationale:** Process detection determines if Hearthstone is running at all. BG game detection determines if overlay should be visible. Both must be true to show overlay.

State machine:
```
                     HS Stopped
                         │
    ┌────────────────────▼────────────────────┐
    │           OVERLAY HIDDEN                │
    │  (hs_running=false, bg_active=false)    │
    └────────────────────┬────────────────────┘
                         │ HearthstoneRunning
                         ▼
    ┌─────────────────────────────────────────┐
    │        WAITING FOR BG GAME              │
    │  (hs_running=true, bg_active=false)     │
    │  Overlay hidden, watching for BG start  │
    └────────────────────┬────────────────────┘
                         │ GameStarted (is_battlegrounds=true)
                         ▼
    ┌─────────────────────────────────────────┐
    │          OVERLAY VISIBLE                │
    │  (hs_running=true, bg_active=true)      │
    └────────────────────┬────────────────────┘
                         │ GameEnded OR HearthstoneStopped
                         ▼
                   Back to appropriate state
```

**Alternatives considered:**
- Single boolean for visibility → Harder to reason about, loses distinction between "HS not running" and "HS running but not in BG"

### Decision 3: Track state in main.rs message handler

**Rationale:** The message handler in `main.rs` already handles `HearthstoneRunning`/`HearthstoneStopped`. Adding two local state variables (`hs_running: bool`, `bg_active: bool`) keeps the logic centralized.

**Alternatives considered:**
- Add visibility state to `OverlayManager` → Couples UI component to game logic
- Add to `GameViewModel` → ViewModel is for display data, not visibility control

### Decision 4: Handle mid-game tracker start via CatchupComplete

**Rationale:** When tracker starts during an active BG game, `CatchupComplete` already provides `is_game_active: bool`. If true and Hearthstone is running, show overlay immediately.

## Risks / Trade-offs

**[Risk] Overlay briefly hidden between games** → Acceptable. User returns to menu, overlay hides, next BG game shows it again. This is the expected behavior.

**[Risk] Non-BG game starts, tracker parses unrelated logs** → Low risk. `is_battlegrounds` flag is only set when BG-specific content (hero powers, tavern tier) is detected. Standard/Wild games won't trigger it.

**[Risk] Tracker starts mid-BG-game but before catchup completes** → `CatchupComplete` handles this. Overlay shows after catchup if game is active.
