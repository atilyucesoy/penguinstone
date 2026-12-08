## ADDED Requirements

### Requirement: UI State Container
The system SHALL provide a ViewModel struct that holds UI-relevant state derived from game events.

#### Scenario: ViewModel holds turn number
- **WHEN** the turn changes in the game
- **THEN** the ViewModel's turn field is updated

#### Scenario: ViewModel holds game active state
- **WHEN** a game starts or ends
- **THEN** the ViewModel's is_game_active field reflects the current state

### Requirement: Cross-Thread Communication Channel
The system SHALL provide a glib channel for sending state updates from the tokio runtime to the GTK4 main thread.

#### Scenario: Sender is thread-safe
- **WHEN** the tokio runtime processes a log event
- **THEN** it can send a message through the channel from any thread

#### Scenario: Receiver integrates with glib
- **WHEN** a message is sent through the channel
- **THEN** the glib main loop receives it and can update UI widgets

### Requirement: Message Types for UI Updates
The system SHALL define message types for different UI update scenarios.

#### Scenario: Turn change message
- **WHEN** a turn change is detected
- **THEN** a TurnChanged(u32) message is sent to the UI

#### Scenario: Game started message
- **WHEN** a new game is detected
- **THEN** a GameStarted message is sent to the UI

#### Scenario: Game ended message
- **WHEN** the game ends (player eliminated or victory)
- **THEN** a GameEnded message is sent to the UI

### Requirement: Thread-Safe ViewModel Updates
The system SHALL ensure ViewModel updates from channel messages are safe and atomic.

#### Scenario: Message processed on main thread
- **WHEN** a channel message arrives
- **THEN** it is processed on the glib main thread where widget updates are safe

#### Scenario: No data races
- **WHEN** multiple log events occur rapidly
- **THEN** messages are queued and processed sequentially

### Requirement: Widget Binding Support
The system SHALL support binding ViewModel fields to widget properties for automatic updates.

#### Scenario: Label bound to turn
- **WHEN** a Label widget is bound to the turn field
- **THEN** it automatically updates when the turn changes

#### Scenario: Panel visibility bound to game state
- **WHEN** a panel's visibility is bound to is_game_active
- **THEN** it shows/hides automatically when game state changes

### Requirement: Event Handler Registration
The system SHALL allow registering handlers for specific message types.

#### Scenario: Handler receives matching messages
- **WHEN** a message type is sent
- **THEN** registered handlers for that type are invoked

#### Scenario: Multiple handlers supported
- **WHEN** multiple handlers are registered for a message type
- **THEN** all handlers are invoked when that message arrives
