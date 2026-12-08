## Why

The original Hearthstone Deck Tracker provides composition guides (tribe strategies) from HSReplay that help players understand which endgame builds to aim for based on the tribes available in the current lobby. This feature is available at https://hsreplay.net/battlegrounds/comps/ and is highly requested for the Linux port. Players need easy access to tier rankings, core cards, and strategic guidance during games.

## What Changes

- Add a new overlay panel displaying composition/tribe guides fetched from the HSReplay API
- Fetch composition guide data from `https://hsreplay.net/api/v1/battlegrounds/comp_guides/` endpoint
- Show tier rankings (S/A/B/C/D based on tier value), difficulty ratings, and primary tribe info
- Display core cards, how to play guide, and "when to commit" guidance for each composition
- Allow users to toggle the composition guide panel visibility
- Parse card references in guide text (format: `[[Card Name||DBF_ID]]`) for display

## Capabilities

### New Capabilities
- `composition-guides-api`: API client methods to fetch composition guide data from HSReplay's public endpoint
- `composition-guides-panel`: GTK4 overlay panel that displays the composition guide tier list and individual comp details

### Modified Capabilities
- `hsreplay-api-client`: Add composition guides endpoint support (new public endpoint, no auth required)

## Impact

- **Code**: 
  - `src/services/api/hsreplay.rs` - Add composition guide structs and fetch methods
  - New `src/ui/composition_viewmodel.rs` - State management for composition data
  - New `src/ui/panels/composition_guides.rs` - GTK4 panel implementation
  - `src/main.rs` - Wire up composition guide panel and message handling
  - `src/ui/viewmodel.rs` - Add CompositionCommand enum variants
- **APIs**: Uses public HSReplay endpoint (no authentication required)
- **Dependencies**: No new dependencies required
- **UI**: New panel that can be shown/hidden, positioned on the overlay
