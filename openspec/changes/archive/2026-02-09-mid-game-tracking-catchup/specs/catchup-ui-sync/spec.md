## ADDED Requirements

### Requirement: Signal catchup completion to UI
The system SHALL send a CatchupComplete message through the UiMessage channel after all historical events have been processed and before switching to tail mode.

#### Scenario: Catchup complete with active game
- **WHEN** catchup finishes and a game is in progress
- **THEN** the system sends UiMessage::CatchupComplete with current turn and phase

#### Scenario: Catchup complete with no game
- **WHEN** catchup finishes but no CREATE_GAME was found or game already ended
- **THEN** the system sends UiMessage::CatchupComplete with turn=0 and phase=None

### Requirement: UI displays accurate state after catchup
The system SHALL update the GameViewModel with reconstructed state so the UI displays correct turn number and phase immediately after catchup.

#### Scenario: Turn counter shows correct value
- **WHEN** CatchupComplete is received with turn=7
- **THEN** the overlay displays "Turn 7"

#### Scenario: Game active state correct
- **WHEN** CatchupComplete is received during an active game
- **THEN** GameViewModel.is_game_active() returns true

### Requirement: Seamless transition to live updates
The system SHALL emit live UiMessage events immediately after catchup completes without duplicating events or missing any new log lines.

#### Scenario: No gap between catchup and live
- **WHEN** new log lines are written during catchup processing
- **THEN** those lines are processed immediately after catchup completes in sequence

#### Scenario: No duplicate events
- **WHEN** transitioning from catchup to live mode
- **THEN** no event is sent twice to the UI channel

### Requirement: Handle empty or new log files
The system SHALL complete catchup gracefully when the log file is empty or contains no game data.

#### Scenario: Empty log file
- **WHEN** Power.log exists but is empty
- **THEN** the system sends CatchupComplete with turn=0, phase=None and begins tailing

#### Scenario: Log file created after tracker starts
- **WHEN** Power.log does not exist when tracker starts
- **THEN** the system waits for file creation and begins tailing from start (position 0)
