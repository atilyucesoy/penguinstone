## Why

The hero guide panel and opponent list panel currently both render on the left side of the overlay, causing them to overlap at game start. This makes the UI confusing and unusable during the hero selection phase. Moving the opponent list to the right side provides a cleaner layout where hero guide (top-left), opponent list (right side below turn tracker), and turn tracker (top-right) each have their own dedicated screen region.

## What Changes

- Reposition the opponent list panel from left side to right side of the screen
- Adjust the opponent board screenshot popup to appear to the LEFT of the opponent list (since list is now on right edge)
- Update geometry calculations to use right-edge margins instead of left-edge margins

## Capabilities

### New Capabilities
- None - this is a modification of existing behavior

### Modified Capabilities
- `overlay-visibility-control`: Panel positioning is changing - opponent list moves from left to right side. The visibility behavior remains the same, but the spatial arrangement changes.

## Impact

**Files Affected:**
- `src/ui/panels/opponent_list.rs` - Main changes to anchor/margin settings and geometry calculations

**No Breaking Changes:**
- This is a visual/layout change only
- No API changes
- No data model changes
- No configuration changes required

**User Impact:**
- Positive: Cleaner, non-overlapping UI layout
- The opponent list will now be on the right side, which may require slight user adjustment
