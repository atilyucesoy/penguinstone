## Context

The Battlegrounds Tracker overlay uses gtk4-layer-shell to create a transparent, click-through overlay on Wayland. Currently it anchors to all screen edges, covering the entire display. This works for single-monitor fullscreen gaming but fails in:

1. **Multi-monitor setups**: Overlay may appear on wrong monitor
2. **Windowed mode**: Overlay covers areas outside the game window
3. **Window moves/resizes**: Overlay doesn't track game position

Hearthstone runs via Wine/Proton, which uses XWayland on Wayland systems. This means we can use X11 APIs to query window geometry even on Wayland compositors.

**Current Architecture:**
- `WindowDetector` polls `/proc/*/cmdline` to detect if Hearthstone is running
- `OverlayManager` creates/destroys layer-shell windows based on running state
- Overlay anchors to all edges (full screen coverage)

## Goals / Non-Goals

**Goals:**
- Detect Hearthstone window position (x, y) and size (width, height) via X11/XWayland
- Position overlay to match game window geometry
- Update overlay position when game window moves or resizes
- Handle graceful fallback when X11 is unavailable

**Non-Goals:**
- Native Wayland window tracking (not possible without compositor cooperation)
- Supporting non-Wine/Proton game installations (native Linux Hearthstone doesn't exist)
- Sub-frame positioning accuracy (polling-based approach is sufficient)
- Window focus detection (deferred to future work)

## Decisions

### Decision 1: Use `x11rb` crate for X11 communication

**Choice:** Use `x11rb` (pure Rust X11 bindings)

**Alternatives considered:**
- `xcb` crate: Lower-level, more verbose, requires unsafe code
- `x11` crate: Older bindings, less maintained
- Shell out to `xdotool`/`xwininfo`: External dependency, parsing overhead

**Rationale:** `x11rb` provides safe, idiomatic Rust bindings with good async support. It's actively maintained and works well with XWayland.

### Decision 2: Find Hearthstone window by WM_CLASS or window name

**Choice:** Search X11 window tree for windows matching "Hearthstone" in WM_NAME or WM_CLASS

**Alternatives considered:**
- Track window by PID: Wine windows may not have correct _NET_WM_PID
- Use window title only: Less reliable, may match other windows

**Rationale:** Wine/Proton sets WM_CLASS to the executable name. Combining WM_CLASS and WM_NAME search provides reliable detection.

### Decision 3: Polling-based geometry updates

**Choice:** Poll window geometry every 500ms (same loop as process detection)

**Alternatives considered:**
- X11 ConfigureNotify events: Requires event loop integration, more complex
- Faster polling (100ms): Unnecessary CPU overhead
- Slower polling (2s): Noticeable lag when moving window

**Rationale:** 500ms provides responsive updates without excessive resource use. The existing polling infrastructure can be extended.

### Decision 4: Overlay positioning strategy

**Choice:** Use gtk4-layer-shell margins to position overlay relative to screen edges

**Approach:**
1. Get game window geometry (x, y, width, height)
2. Set layer-shell margins: left=x, top=y
3. Set fixed window size: width, height
4. Remove edge anchors (no longer full-screen)

**Alternatives considered:**
- Create overlay as child of game window: Not possible with layer-shell
- Use absolute positioning with GtkFixed: Layer-shell handles positioning

**Rationale:** gtk4-layer-shell margins provide the positioning control we need while maintaining click-through and overlay behavior.

### Decision 5: Fallback behavior

**Choice:** Fall back to full-screen overlay if X11 connection fails

**Behavior:**
- On startup, attempt X11 connection
- If connection fails, log warning and use current full-screen mode
- If connection drops mid-session, continue with last known geometry

**Rationale:** Graceful degradation ensures the tracker remains functional even if X11 is unavailable.

## Risks / Trade-offs

**[Risk] X11 connection may fail on pure Wayland setups without XWayland**
→ Mitigation: Detect XWayland availability, fall back to full-screen overlay with user notification

**[Risk] Window geometry polling adds CPU overhead**
→ Mitigation: Combine with existing process polling loop (no additional timer)

**[Risk] Wine window may have different WM_CLASS across versions**
→ Mitigation: Search for multiple patterns ("Hearthstone", "hearthstone.exe"), log matches for debugging

**[Risk] Brief position mismatch during window move**
→ Mitigation: 500ms polling is acceptable trade-off; sub-100ms accuracy not required for static overlay

**[Trade-off] Added dependency on x11rb**
→ Acceptable: Required for core functionality, well-maintained crate

## Open Questions

1. **Should we cache the X11 connection or reconnect on each poll?**
   - Leaning toward: Keep persistent connection, reconnect on failure

2. **What if multiple windows match "Hearthstone"?**
   - Proposal: Use the largest window, or the one with focus if detectable
