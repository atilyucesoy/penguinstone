## ADDED Requirements

### Requirement: Opponent list positioned on right side
The opponent list panel SHALL be positioned on the right side of the overlay, below the turn tracker area.

#### Scenario: Initial position at game start
- **WHEN** a Battlegrounds game starts and opponent list is shown
- **THEN** opponent list appears anchored to the right edge of the screen with appropriate top margin

#### Scenario: Position updates with game window
- **WHEN** Hearthstone window geometry changes (resize/move)
- **THEN** opponent list repositions to stay inside the right edge of the game window

### Requirement: Opponent list popup appears left of list
The opponent board screenshot popup SHALL appear to the LEFT of the opponent list (not right) to avoid being clipped off-screen.

#### Scenario: Hover shows popup on left
- **WHEN** user hovers over an opponent in the list
- **THEN** the board screenshot popup appears to the LEFT of the opponent list
- **AND** popup is fully visible on screen

### Requirement: No overlap with hero picker
The opponent list SHALL NOT overlap with the hero picker panel.

#### Scenario: Both panels visible during hero selection
- **WHEN** hero picker is shown (during hero selection phase)
- **AND** opponent list is shown
- **THEN** hero picker remains on left side
- **AND** opponent list remains on right side
- **AND** panels do not overlap
