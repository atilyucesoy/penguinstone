## Why

During gameplay, the hero picking panel shows hero statistics and guides during the hero selection phase. However, unlike the composition guides panel, users cannot minimize the hero guides to reduce screen clutter while still having quick access to restore them. This creates inconsistent UX between overlay panels and limits user control over screen real estate.

## What Changes

- Add a minimize button to the hero picking panel header
- Create a small restore button window that appears when the panel is minimized
- Implement minimize/maximize state management in HeroPickingViewModel
- Follow the same two-window pattern used by composition guides for consistency

## Capabilities

### New Capabilities
- `hero-panel-minimize`: Minimize/maximize functionality for the hero picking panel, including minimize button, restore button window, and state management

### Modified Capabilities
- `hero-picking-panel`: Add minimize button to panel header and modify visibility logic to support minimized state

## Impact

- **UI**: `src/ui/panels/hero_picking.rs` - Add minimize button, create restore button window, modify show/hide logic
- **ViewModel**: `src/ui/hero_picking_viewmodel.rs` - Add minimized state tracking with getter/setter methods
- **CSS**: May need styling for minimize/restore buttons consistent with composition guides
- **User Experience**: Consistent minimize behavior across overlay panels
