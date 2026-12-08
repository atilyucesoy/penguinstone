## Context

The battlegrounds tracker overlay currently displays at all times, even when Hearthstone isn't running. This creates a poor user experience - users must manually start/stop the tracker or deal with a floating overlay covering other applications.

Current state:
- GTK4 overlay window is always visible when tracker is running
- No awareness of whether Hearthstone is actually running
- Hearthstone runs via Wine/Proton (Bottles) on Linux, appearing as `Hearthstone.exe` in cmdline

Constraints:
- Must support Wine/Proton processes (primary use case)
- Wayland has limited window focus detection (compositor-specific protocols)
- Should not add heavy dependencies
- Polling must be efficient (low CPU usage)

## Goals / Non-Goals

**Goals:**
- Automatically show overlay when Hearthstone is detected running
- Automatically hide overlay when Hearthstone exits
- Provide configuration option to disable auto-hide
- Support Hearthstone running via Bottles/Wine/Proton
- Keep implementation simple and maintainable

**Non-Goals:**
- Window focus detection (deferred to Phase 7 - requires compositor-specific code)
- X11-specific window detection (Phase 7)
- Support for native Windows Hearthstone (not applicable on Linux)
- Detecting which monitor Hearthstone is on

## Decisions

### Decision 1: Process Detection via `/proc` filesystem

**Choice:** Scan `/proc/*/cmdline` for processes containing "Hearthstone.exe"

**Rationale:**
- Works universally on Linux regardless of display server (Wayland/X11)
- No additional dependencies required (just `std::fs`)
- Wine/Proton processes have Windows paths in cmdline, making detection reliable
- Tested: cmdline shows `C:\Program Files (x86)\Hearthstone\Hearthstone.exe`

**Alternatives considered:**
- `sysinfo` crate: Adds dependency, abstracts away control
- D-Bus/compositor protocols: Compositor-specific, complex, not needed yet
- `pgrep`/shell commands: Less robust, subprocess overhead

### Decision 2: Polling interval of 2 seconds

**Choice:** Check for Hearthstone process every 2 seconds

**Rationale:**
- Low CPU overhead (<0.1% even on slow machines)
- 2-second delay is imperceptible for show/hide transitions
- Balances responsiveness with efficiency

**Alternatives considered:**
- 1 second: Slightly higher CPU, minimal UX improvement
- 5 seconds: Too sluggish, noticeable delay when game exits
- inotify/process events: Complex, overkill for this use case

### Decision 3: Service-based architecture with async channel

**Choice:** Create `WindowDetector` service that sends visibility messages via channel

**Rationale:**
- Matches existing architecture (`LogWatcher` → channel → UI)
- Decouples detection logic from UI
- Allows future extension (focus detection, window position)
- Testable via mock channels

**Architecture:**
```
WindowDetector (tokio task) ──► channel ──► glib::spawn_future_local ──► OverlayWindow.set_visible()
```

### Decision 4: Simple state machine for visibility

**Choice:** Two states - `HearthstoneRunning` and `HearthstoneStopped`

**Rationale:**
- Minimal complexity for the requirement
- Only emit events on state change (not every poll)
- Easy to extend later (add Focused/Unfocused states)

**State transitions:**
```
                 [process detected]
    Stopped ─────────────────────────► Running
       ▲                                  │
       │                                  │
       └──────────────────────────────────┘
                [process not found]
```

### Decision 5: Configuration in existing config structure (future)

**Choice:** Add `auto_hide_overlay: bool` option (default: true)

**Rationale:**
- Some users may want overlay always visible
- Simple boolean toggle
- Will be part of Phase 4 config system

**For now:** Hard-code enabled; config integration comes with Phase 4.

## Risks / Trade-offs

**[Risk] Process scan may be slow with many processes**
→ Mitigation: Early exit on match, only read cmdline (not full /proc/PID)

**[Risk] Hearthstone process name may change**
→ Mitigation: Search for "Hearthstone" substring, not exact path

**[Risk] Multiple Hearthstone instances**
→ Mitigation: Treat any match as "running" - edge case unlikely

**[Trade-off] No focus detection initially**
→ Acceptable: Process detection provides 90% of value; focus detection adds complexity for marginal benefit

**[Trade-off] 2-second polling latency**
→ Acceptable: Imperceptible in practice; instant detection would require kernel-level hooks
