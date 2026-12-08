## Context

The composition guides overlay is a layer-shell window (`CompositionGuidesWindow`) that displays Battlegrounds composition strategies. It uses a `CompositionGuidesViewModel` to manage state including visibility, loading state, and which composition is expanded.

Currently, the window is either visible or hidden. Users want a third state: minimized - where the guides are collapsed to a small restore button so they can reclaim screen space without fully hiding the overlay.

**Current architecture:**
- `composition_guides.rs` - GTK4 Window with layer-shell overlay
- `composition_viewmodel.rs` - State management (guides, loading state, visibility, expanded_id)
- The window uses layer-shell anchoring to position at bottom-right of Hearthstone window

## Goals / Non-Goals

**Goals:**
- Allow users to minimize the composition guides to a small button
- Provide intuitive restore functionality via click
- Keep the minimized button positioned relative to Hearthstone window
- Maintain existing visibility control semantics (external hide/show should be independent)

**Non-Goals:**
- Keyboard shortcut for minimize/restore (future feature)
- Multiple minimized panels at once (only composition guides for now)
- Persistent minimized state across game sessions
- Animation during minimize/restore transitions

## Decisions

### Decision 1: Two separate layer-shell windows
**Choice:** Create a separate `MinimizedRestoreButton` window rather than morphing the existing window.

**Rationale:**
- Simpler to manage: one window is always hidden when the other is visible
- Avoids complex resize/reposition logic during state transitions
- Each window has its own fixed geometry - easier to maintain
- Layer-shell windows work better with stable configurations

**Alternatives considered:**
- Single window that resizes: More complex, would require dynamic content swapping and size management
- GTK revealer within existing window: Doesn't work well for repositioning to different anchor point

### Decision 2: Minimized state in viewmodel
**Choice:** Add `minimized: bool` field to `CompositionGuidesViewModel`, separate from `visible`.

**Rationale:**
- Clean separation: `visible` controls external show/hide, `minimized` controls user's in-panel preference
- When `visible && !minimized` → show full panel
- When `visible && minimized` → show restore button
- When `!visible` → hide both (but remember minimized state)

### Decision 3: Restore button position
**Choice:** Position restore button at bottom-right of Hearthstone window, similar to full panel.

**Rationale:**
- Consistent with where the panel was - user knows where to look
- Uses same `update_geometry()` pattern as main panel
- Small button won't obstruct gameplay

### Decision 4: Minimize button styling
**Choice:** Use underscore character "−" (minus sign) styled like OS minimize buttons.

**Rationale:**
- Universal recognition as minimize action
- Simple to implement with GTK Label + CSS styling
- Matches user's expectation from their feature request

### Decision 5: Window visibility coordination in CompositionGuidesWindow
**Choice:** The `CompositionGuidesWindow` struct will own both windows and coordinate their visibility.

**Rationale:**
- Single place to manage show/hide logic
- `show()` checks minimized state to decide which window to display
- Internal methods `show_full_panel()` / `show_minimized_button()` for clarity

## Risks / Trade-offs

**Risk:** Two windows may have slight z-order issues on some compositors
→ **Mitigation:** Both windows use same layer (Overlay) and namespace prefix; testing on Wayland compositors

**Risk:** Minimize button click area may be small and hard to target
→ **Mitigation:** Ensure button has adequate padding (at least 8px around icon)

**Trade-off:** Separate windows mean duplicate geometry update logic
→ **Accepted:** Logic is simple (set margins based on game geometry), minor duplication for cleaner architecture

**Trade-off:** No animation makes transition feel abrupt
→ **Accepted:** Animation is non-goal; can be added later if desired
