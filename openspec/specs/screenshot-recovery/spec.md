## ADDED Requirements

### Requirement: Derive game ID from log timestamp
The system SHALL derive a unique game identifier from the timestamp in the Power.log file near the CREATE_GAME event, ensuring the same game session always maps to the same screenshot folder.

#### Scenario: Game ID derived from log timestamp
- **WHEN** a CREATE_GAME event is detected
- **AND** the log line timestamp is successfully parsed (format: `D HH:MM:SS.mmmmmmm`)
- **THEN** the system SHALL generate a game ID in format `game_<YYYYMMDD>_<HHMMSS>_<mmm>` using the current date and parsed time

#### Scenario: Game ID fallback on parse failure
- **WHEN** a CREATE_GAME event is detected
- **AND** the log line timestamp cannot be parsed
- **THEN** the system SHALL fall back to generating a game ID based on the current system timestamp

### Requirement: Recover existing screenshots on catchup
The system SHALL check for and recover existing screenshots when initializing storage for a game that may already have screenshots from a previous tracker session.

#### Scenario: Recovery finds existing folder
- **WHEN** screenshot storage is initialized for a game ID
- **AND** a screenshot folder already exists for that game ID
- **THEN** the system SHALL scan the folder for existing `opponent_*.png` files
- **AND** the system SHALL populate the internal tracking with recovered screenshot paths

#### Scenario: Recovery with no existing folder
- **WHEN** screenshot storage is initialized for a game ID
- **AND** no screenshot folder exists for that game ID
- **THEN** the system SHALL create a new folder and start with empty screenshot tracking

#### Scenario: Recovered screenshots available for display
- **WHEN** screenshot storage has recovered existing screenshots
- **AND** the opponent list requests a screenshot path for a player ID
- **THEN** the system SHALL return the recovered screenshot path if it exists

### Requirement: Clean up stale screenshot folders
The system SHALL remove screenshot folders older than 24 hours on startup to prevent accumulation of orphaned data.

#### Scenario: Stale folder cleanup on startup
- **WHEN** the tracker starts
- **THEN** the system SHALL scan `/tmp/battlegrounds-tracker/screenshots/` for folders
- **AND** the system SHALL delete folders whose modification time is more than 24 hours ago

#### Scenario: Current game folder preserved
- **WHEN** stale folder cleanup runs
- **AND** a folder's modification time is less than 24 hours ago
- **THEN** the system SHALL NOT delete that folder
