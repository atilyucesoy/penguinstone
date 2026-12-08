## ADDED Requirements

### Requirement: Find latest game start position
The system SHALL scan backward from the end of the Power.log file to locate the byte position of the most recent `CREATE_GAME` log entry.

#### Scenario: Log file contains one game
- **WHEN** the log file contains exactly one CREATE_GAME entry
- **THEN** the system returns the byte position immediately before that CREATE_GAME line

#### Scenario: Log file contains multiple games
- **WHEN** the log file contains multiple CREATE_GAME entries from previous sessions
- **THEN** the system returns the byte position of the most recent (closest to EOF) CREATE_GAME entry

#### Scenario: Log file contains no games
- **WHEN** the log file exists but contains no CREATE_GAME entry
- **THEN** the system returns None indicating no game to catch up

#### Scenario: Log file does not exist
- **WHEN** the Power.log file does not exist at the expected path
- **THEN** the system returns None without error

### Requirement: Efficient backward scanning
The system SHALL read the log file in reverse using chunked reads rather than loading the entire file into memory.

#### Scenario: Large log file performance
- **WHEN** the log file is 10MB or larger
- **THEN** the system locates the latest CREATE_GAME position in under 1 second

#### Scenario: Memory efficiency
- **WHEN** scanning a log file of any size
- **THEN** the system uses a fixed-size buffer (64KB) regardless of file size

### Requirement: Handle partial lines at chunk boundaries
The system SHALL correctly handle CREATE_GAME markers that span chunk boundaries during backward scanning.

#### Scenario: CREATE_GAME spans chunk boundary
- **WHEN** the CREATE_GAME text is split across two read chunks
- **THEN** the system correctly identifies and returns the position of that CREATE_GAME entry
