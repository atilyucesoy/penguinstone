## Why

The `UiMessage` enum has grown to 23 variants mixing low-level game events, high-level commands, API responses, and window lifecycle messages. This violates single responsibility, makes the codebase harder to navigate, and will become unwieldy as new features (combat simulator, trinkets, quests) add more message types.

## What Changes

- Split the monolithic `UiMessage` enum into domain-specific nested enums
- Introduce a new `UiCommand` enum as the top-level container with categorical variants
- Create separate enums for: Game events, Hero picking, Window/geometry, Opponents, Session tracking
- Update all message senders and handlers to use the new nested structure
- **NOT BREAKING**: Internal refactor only, no public API changes

## Capabilities

### New Capabilities

- `ui-message-structure`: Defines the new hierarchical message enum structure with domain-specific groupings (GameCommand, HeroPickingCommand, WindowCommand, OpponentCommand, SessionCommand)

### Modified Capabilities

_(None - this is a pure refactor that doesn't change spec-level behavior)_

## Impact

- **Code affected:**
  - `src/ui/viewmodel.rs` - Primary change location (enum definitions, UiSender methods)
  - `src/main.rs` - Message handler match statements (glib::spawn_future_local closure)
  - `src/controller.rs` - Message sending calls
  - Any other files that construct or match on UiMessage variants

- **Testing:** Existing functionality unchanged; manual testing confirms overlay still works
- **Dependencies:** None
- **Risk:** Low - mechanical refactor with compiler-guided changes
