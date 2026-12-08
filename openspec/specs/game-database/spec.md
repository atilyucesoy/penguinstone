# Game Database Specification

SQLite database for persisting session and game data using XDG Base Directory specification.

## ADDED Requirements

### Requirement: Database initialization
The system SHALL create a SQLite database at `$XDG_DATA_HOME/battlegrounds-tracker/tracker.db` on first run. If the directory does not exist, it SHALL be created. The database SHALL use WAL mode for crash recovery.

#### Scenario: First run creates database
- **WHEN** the tracker starts for the first time
- **THEN** a SQLite database file is created at the XDG data directory
- **THEN** the database contains `sessions` and `games` tables

#### Scenario: Database directory creation
- **WHEN** `~/.local/share/battlegrounds-tracker/` does not exist
- **THEN** the directory is created with appropriate permissions
- **THEN** the database file is created inside it

### Requirement: Sessions table schema
The system SHALL maintain a `sessions` table with the following columns: `id` (auto-increment primary key), `started_at` (ISO8601 text, not null), `ended_at` (ISO8601 text, nullable), `notes` (text, nullable).

#### Scenario: Session record structure
- **WHEN** a new session is created
- **THEN** the session has an auto-generated id
- **THEN** `started_at` contains the current timestamp in ISO8601 format
- **THEN** `ended_at` is NULL until the session is ended

### Requirement: Games table schema
The system SHALL maintain a `games` table with the following columns: `id` (auto-increment primary key), `session_id` (foreign key to sessions), `hero_card_id` (text, not null), `placement` (integer 1-8, not null), `duration_secs` (integer, nullable), `played_at` (ISO8601 text, not null).

#### Scenario: Game record structure
- **WHEN** a game is recorded
- **THEN** the game references a valid session_id
- **THEN** placement is constrained between 1 and 8 inclusive

#### Scenario: Foreign key enforcement
- **WHEN** attempting to insert a game with non-existent session_id
- **THEN** the insert fails with a foreign key constraint error

### Requirement: Record game result
The system SHALL provide a method to record a game result with session_id, hero_card_id, placement, and optional duration. The `played_at` timestamp SHALL be set automatically to the current time.

#### Scenario: Recording a completed game
- **WHEN** a game ends with hero "BG_Hero_Hooktusk" and placement 2
- **THEN** a row is inserted into the games table with those values
- **THEN** `played_at` is set to the current UTC timestamp

### Requirement: Query games by session
The system SHALL provide a method to retrieve all games for a given session_id, ordered by `played_at` descending.

#### Scenario: Retrieving session games
- **WHEN** querying games for session_id 1 with 3 recorded games
- **THEN** all 3 games are returned
- **THEN** games are ordered newest first

### Requirement: Get or create current session
The system SHALL provide a method that returns the current active session, creating one if none exists. An active session is the most recent session where `ended_at` is NULL.

#### Scenario: No existing session
- **WHEN** the sessions table is empty
- **THEN** a new session is created
- **THEN** the new session is returned

#### Scenario: Active session exists
- **WHEN** a session with `ended_at` NULL exists
- **THEN** that session is returned without creating a new one

#### Scenario: Only ended sessions exist
- **WHEN** all sessions have `ended_at` set
- **THEN** a new session is created and returned

### Requirement: End current session
The system SHALL provide a method to end the current session by setting its `ended_at` timestamp.

#### Scenario: Ending a session
- **WHEN** the current session is ended
- **THEN** the session's `ended_at` is set to the current timestamp
- **THEN** subsequent calls to get_or_create_session return a new session

### Requirement: Session statistics query
The system SHALL provide a method to calculate statistics for a session: games_played, total_placement, top4_count (placements 1-4), first_place_count.

#### Scenario: Statistics for session with games
- **WHEN** session has games with placements [1, 2, 5, 3]
- **THEN** games_played is 4
- **THEN** total_placement is 11
- **THEN** top4_count is 3
- **THEN** first_place_count is 1

#### Scenario: Statistics for empty session
- **WHEN** session has no games
- **THEN** all statistics are 0
