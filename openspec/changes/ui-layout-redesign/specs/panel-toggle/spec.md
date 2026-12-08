## ADDED Requirements

### Requirement: Control bar window
The system SHALL display a control bar window containing turn information and guide toggle buttons.

#### Scenario: Control bar positioned at top-right
- **WHEN** a Battlegrounds game is active
- **THEN** the control bar window SHALL appear at the top-right of the game window
- **AND** the control bar SHALL contain the turn counter, hero guide button, and composition guide button

#### Scenario: Control bar hidden outside game
- **WHEN** no Battlegrounds game is active
- **THEN** the control bar window SHALL be hidden

### Requirement: Guide toggle buttons
The system SHALL provide "HG" and "CG" buttons to switch between hero guide and composition guide.

#### Scenario: Hero guide button shows hero guide
- **WHEN** user clicks the "HG" (Hero Guide) button
- **THEN** the hero guide panel SHALL become visible
- **AND** the composition guide panel SHALL become hidden
- **AND** the HG button SHALL be visually highlighted as active

#### Scenario: Composition guide button shows composition guide
- **WHEN** user clicks the "CG" (Composition Guide) button
- **THEN** the composition guide panel SHALL become visible
- **AND** the hero guide panel SHALL become hidden
- **AND** the CG button SHALL be visually highlighted as active

#### Scenario: Default guide on game start
- **WHEN** a Battlegrounds game starts
- **AND** hero selection has not yet occurred
- **THEN** the hero guide SHALL be the active guide by default

#### Scenario: Active button visual feedback
- **WHEN** a guide button is active
- **THEN** the button SHALL have a highlighted background color
- **AND** the inactive button SHALL have a dimmed appearance

### Requirement: Active guide state persistence
The system SHALL remember which guide was last active within a game session.

#### Scenario: Toggle state preserved during game
- **WHEN** user switches from composition guide to hero guide
- **AND** the overlay is hidden and shown again (e.g., alt-tab)
- **THEN** the hero guide SHALL still be the active guide

#### Scenario: Default guide on new game
- **WHEN** a new Battlegrounds game starts
- **THEN** the active guide SHALL reset to the default (hero guide)

### Requirement: Turn counter in control bar
The system SHALL display the current turn number in the control bar.

#### Scenario: Turn counter updates
- **WHEN** a new turn begins
- **THEN** the turn counter in the control bar SHALL update to show the new turn number

#### Scenario: Turn counter format
- **WHEN** the turn counter is displayed
- **THEN** it SHALL show text in the format "Turn: N" where N is the turn number

### Requirement: Guide panel shared position
The hero guide and composition guide panels SHALL occupy the same screen position (right side of game window).

#### Scenario: Guide panel position
- **WHEN** either guide panel is visible
- **THEN** it SHALL be positioned on the right side of the game window
- **AND** both panels SHALL use identical margin calculations

#### Scenario: No overlap with opponent list
- **WHEN** a guide panel is visible
- **AND** the opponent list is visible on the left side
- **THEN** the guide panel SHALL NOT overlap with the opponent list
