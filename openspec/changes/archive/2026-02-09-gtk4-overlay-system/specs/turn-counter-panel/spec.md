## ADDED Requirements

### Requirement: Turn Counter Display
The system SHALL display the current game turn number in a dedicated panel.

#### Scenario: Turn number shown
- **WHEN** a game is in progress
- **THEN** the current turn number is displayed in the turn counter panel

#### Scenario: Initial turn display
- **WHEN** a game starts (turn 0)
- **THEN** the turn counter shows "Turn: 0" or appropriate initial state

### Requirement: Real-Time Turn Updates
The system SHALL update the turn counter immediately when turn changes are detected.

#### Scenario: Turn increments
- **WHEN** a TURN tag change event is received from the log parser
- **THEN** the turn counter panel updates to show the new turn number

#### Scenario: Update latency
- **WHEN** a turn change occurs in the game
- **THEN** the panel updates within 100ms of the log line being parsed

### Requirement: Turn Counter Positioning
The system SHALL position the turn counter panel in a fixed location that doesn't obstruct gameplay.

#### Scenario: Default position
- **WHEN** the turn counter panel is shown
- **THEN** it appears in the top-left corner of the screen

#### Scenario: Panel size
- **WHEN** the turn counter is displayed
- **THEN** it is sized to fit the turn text with minimal padding

### Requirement: Turn Counter Visibility
The system SHALL show the turn counter only when a game is active.

#### Scenario: Panel shown during game
- **WHEN** a Battlegrounds game is detected (is_battlegrounds = true)
- **THEN** the turn counter panel is shown

#### Scenario: Panel hidden outside game
- **WHEN** no game is active or a non-Battlegrounds game is detected
- **THEN** the turn counter panel is hidden

### Requirement: Turn Counter Styling
The system SHALL style the turn counter for readability over game content.

#### Scenario: Text is readable
- **WHEN** the turn counter is displayed
- **THEN** the text has high contrast against a semi-transparent background

#### Scenario: Consistent font
- **WHEN** the turn counter displays text
- **THEN** it uses a clear, legible font at an appropriate size
