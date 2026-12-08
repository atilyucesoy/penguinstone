## ADDED Requirements

### Requirement: Overlay hidden when Hearthstone not running
The overlay SHALL be hidden when Hearthstone.exe is not detected as a running process.

#### Scenario: Hearthstone closes
- **WHEN** Hearthstone process stops (HearthstoneStopped message received)
- **THEN** overlay is hidden regardless of game state

### Requirement: Overlay hidden when not in Battlegrounds game
The overlay SHALL remain hidden while Hearthstone is running but no Battlegrounds game is active.

#### Scenario: Hearthstone starts, no game yet
- **WHEN** Hearthstone process starts (HearthstoneRunning message received)
- **AND** no Battlegrounds game is in progress
- **THEN** overlay remains hidden

#### Scenario: In main menu between BG games
- **WHEN** a Battlegrounds game ends (GameEnded message received)
- **AND** Hearthstone is still running
- **THEN** overlay is hidden

#### Scenario: Playing non-BG game mode
- **WHEN** Hearthstone is running
- **AND** user is playing Standard, Wild, Arena, or other non-BG mode
- **THEN** overlay remains hidden (GameStarted not sent for non-BG games)

### Requirement: Overlay shown during Battlegrounds game
The overlay SHALL be visible when both Hearthstone is running AND a Battlegrounds game is active.

#### Scenario: Battlegrounds game starts
- **WHEN** Hearthstone is running
- **AND** a Battlegrounds game starts (GameStarted message after is_battlegrounds=true)
- **THEN** overlay is shown

#### Scenario: Throughout BG game
- **WHEN** a Battlegrounds game is active (from hero selection through game end)
- **THEN** overlay remains visible

### Requirement: Overlay shown after mid-game catchup
The overlay SHALL be shown if tracker starts while a Battlegrounds game is already in progress.

#### Scenario: Tracker starts during active BG game
- **WHEN** tracker starts and performs catchup
- **AND** CatchupComplete indicates is_game_active=true
- **AND** Hearthstone is running
- **THEN** overlay is shown immediately after catchup completes

#### Scenario: Tracker starts with no active game
- **WHEN** tracker starts and performs catchup
- **AND** CatchupComplete indicates is_game_active=false
- **THEN** overlay remains hidden until next BG game starts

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
