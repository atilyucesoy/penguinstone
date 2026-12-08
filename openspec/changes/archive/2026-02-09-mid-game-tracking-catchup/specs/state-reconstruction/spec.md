## ADDED Requirements

### Requirement: Replay historical events to reconstruct state
The system SHALL process all log events from the latest CREATE_GAME position to EOF through the existing LogParser and GameState pipeline to rebuild complete game state.

#### Scenario: Reconstruct turn count mid-game
- **WHEN** the tracker starts during turn 5 of a Battlegrounds game
- **THEN** the GameState bg_turn equals 5 after catchup completes

#### Scenario: Reconstruct current phase
- **WHEN** the tracker starts during the combat phase
- **THEN** the GameState phase equals BgPhase::Combat after catchup completes

#### Scenario: Reconstruct player information
- **WHEN** the tracker starts after hero selection
- **THEN** the GameState contains all 8 BgPlayer entries with correct hero_card_id values

#### Scenario: Reconstruct entity state
- **WHEN** the tracker starts mid-game
- **THEN** the EntityManager contains all entities created since CREATE_GAME with current tag values

### Requirement: Preserve event ordering during reconstruction
The system SHALL process historical events in the same chronological order they appear in the log file.

#### Scenario: Tag changes applied in order
- **WHEN** an entity has multiple TAG_CHANGE events in the log
- **THEN** the final entity state reflects all changes applied in sequence

#### Scenario: Phase transitions tracked correctly
- **WHEN** the log contains Recruit → Combat → Recruit phase transitions
- **THEN** the bg_turn counter increments correctly for each Recruit phase entry

### Requirement: Skip irrelevant log lines during reconstruction
The system SHALL skip non-Power log lines and incomplete entity blocks during reconstruction without failing.

#### Scenario: Non-Power lines ignored
- **WHEN** the log contains Zone.ChangeZone or other non-Power entries
- **THEN** those lines are skipped without affecting state reconstruction

#### Scenario: Malformed lines handled gracefully
- **WHEN** the log contains truncated or corrupted lines
- **THEN** the system continues processing subsequent valid lines
