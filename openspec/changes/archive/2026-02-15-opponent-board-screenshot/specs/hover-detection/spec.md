## ADDED Requirements

### Requirement: Query global mouse position
The system SHALL query the global mouse cursor position using X11's `query_pointer` function, which works for both X11 and XWayland environments.

#### Scenario: Position available on X11
- **WHEN** Hearthstone is running under X11 or XWayland
- **THEN** the system SHALL successfully query the current mouse cursor coordinates relative to the root window

#### Scenario: Position query failure
- **WHEN** the X11 connection fails or is unavailable
- **THEN** the system SHALL handle the error gracefully without crashing

### Requirement: Calculate opponent portrait regions
The system SHALL calculate the screen regions for each opponent portrait on the leaderboard, based on the Hearthstone window geometry.

#### Scenario: Portrait regions at reference resolution
- **WHEN** the Hearthstone window is 1920x1080 pixels
- **THEN** the system SHALL calculate 7 opponent portrait regions (excluding the local player) on the left side of the screen

#### Scenario: Portrait regions scale with resolution
- **WHEN** the Hearthstone window size changes
- **THEN** the system SHALL recalculate portrait regions proportionally

### Requirement: Poll mouse position during game
The system SHALL poll the mouse position at regular intervals (every 50ms) during an active Battlegrounds game to detect hover events.

#### Scenario: Polling starts when game active
- **WHEN** a Battlegrounds game is in progress (HeroSelection, Recruit, or Combat phase)
- **AND** Hearthstone is detected as running
- **THEN** the system SHALL poll mouse position every 50 milliseconds

#### Scenario: Polling stops when game inactive
- **WHEN** the game phase is None or GameOver
- **OR** Hearthstone is not running
- **THEN** the system SHALL stop polling mouse position

### Requirement: Detect hover enter events
The system SHALL emit a hover enter event when the mouse cursor moves into an opponent portrait region.

#### Scenario: Hover enter detected
- **WHEN** the mouse cursor moves from outside all portrait regions to inside one portrait region
- **THEN** the system SHALL emit a HoverEnter event with the opponent player ID

#### Scenario: No duplicate enter events
- **WHEN** the mouse cursor remains within the same portrait region across multiple polls
- **THEN** the system SHALL NOT emit additional HoverEnter events

### Requirement: Detect hover leave events
The system SHALL emit a hover leave event when the mouse cursor moves out of an opponent portrait region.

#### Scenario: Hover leave detected
- **WHEN** the mouse cursor moves from inside a portrait region to outside all portrait regions
- **THEN** the system SHALL emit a HoverLeave event

#### Scenario: Hover transition between opponents
- **WHEN** the mouse cursor moves directly from one opponent's portrait region to another's
- **THEN** the system SHALL emit HoverLeave for the first opponent, then HoverEnter for the second
