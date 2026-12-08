## Why

The composition guides overlay, while helpful during gameplay, can obstruct vision when not actively needed. Users want the ability to temporarily minimize the guides to a small button at the bottom of the Hearthstone window, and restore them with a single click - similar to window minimize behavior in desktop operating systems.

## What Changes

- Add a minimize button (similar to OS window minimize button) to the composition guides window header
- When minimized, the full guide panel collapses to a small restore button positioned at the bottom of the Hearthstone window
- Clicking the restore button brings back the full composition guides panel
- The minimized state is tracked in the viewmodel and persists until the user restores or the game ends

## Capabilities

### New Capabilities
- `composition-guide-minimize`: Minimize/restore functionality for the composition guides panel, including minimize button, minimized button widget, and state management

### Modified Capabilities
- None (this is additive functionality to the existing composition guides)

## Impact

- **UI Components**: 
  - `composition_guides.rs` - Add minimize button to header, handle minimize state, create minimized button widget
  - `composition_viewmodel.rs` - Add minimized state tracking
- **CSS**: New styles for minimize button, minimized button appearance
- **State Management**: New `minimized` state in viewmodel (separate from `visible`)
- **Window Positioning**: Minimized button needs to be positioned at bottom of Hearthstone window
