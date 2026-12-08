## MODIFIED Requirements

### Requirement: Position popup at top-center
The system SHALL position the popup overlay at the top-center of the game window, providing a prominent view of the opponent's board.

#### Scenario: Popup positioned at top-center
- **WHEN** a HoverEnter event is received for an opponent
- **AND** a screenshot exists for that opponent
- **THEN** the system SHALL display the popup centered horizontally at the top of the game window
- **AND** the popup SHALL have a small margin from the top edge (approximately 10-20 pixels)

#### Scenario: Popup centered horizontally
- **WHEN** the popup is displayed
- **THEN** the popup SHALL be horizontally centered within the game window bounds
- **AND** the popup position SHALL NOT depend on cursor position

#### Scenario: Popup adjusts to game window size
- **WHEN** the game window is resized or moved
- **AND** the popup is visible
- **THEN** the popup position SHALL update to remain centered at the top of the new game window bounds

### Requirement: Popup within screen bounds
The system SHALL ensure the popup remains fully visible on screen.

#### Scenario: Popup constrained to screen
- **WHEN** the popup would extend beyond screen edges
- **THEN** the system SHALL adjust the position to keep the popup fully visible
- **AND** horizontal centering takes priority over strict top-center positioning
