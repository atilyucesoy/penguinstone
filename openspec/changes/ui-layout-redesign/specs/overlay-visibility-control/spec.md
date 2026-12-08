## MODIFIED Requirements

### Requirement: Opponent list positioned on left side
The opponent list panel SHALL be positioned on the LEFT side of the overlay, below the hero picking area.

#### Scenario: Initial position at game start
- **WHEN** a Battlegrounds game starts and opponent list is shown
- **THEN** opponent list appears anchored to the LEFT edge of the game window with appropriate top margin

#### Scenario: Position updates with game window
- **WHEN** Hearthstone window geometry changes (resize/move)
- **THEN** opponent list repositions to stay inside the LEFT edge of the game window

### Requirement: Opponent list popup appears right of list
The opponent board screenshot popup SHALL appear to the RIGHT of the opponent list when triggered from list hover, but SHALL be positioned at top-center for primary viewing.

#### Scenario: Hover shows popup at top-center
- **WHEN** user hovers over an opponent in the list
- **THEN** the board screenshot popup appears at the TOP-CENTER of the game window
- **AND** popup is fully visible on screen

### Requirement: No overlap with guide panels
The opponent list SHALL NOT overlap with the guide panels on the right side.

#### Scenario: Both panels visible during gameplay
- **WHEN** guide panel is shown (hero or composition)
- **AND** opponent list is shown
- **THEN** opponent list remains on LEFT side
- **AND** guide panel remains on RIGHT side
- **AND** panels do not overlap
