## ADDED Requirements

### Requirement: Hot path code MUST NOT panic on invalid state

Production code that runs during gameplay (hot paths) SHALL handle unexpected state defensively without panicking. Invalid state SHALL be corrected to safe defaults rather than crashing the application.

#### Scenario: Negative turn number during combat
- **WHEN** the game state reports a negative turn number (which should never happen)
- **THEN** the system SHALL treat it as turn 0 without panicking

### Requirement: Startup code MAY panic on unrecoverable failures

Code that runs at application startup MAY use `expect()` for truly unrecoverable failures where no meaningful recovery is possible and the error message is descriptive.

#### Scenario: Log file creation fails
- **WHEN** the application cannot create the log file at startup
- **THEN** the system SHALL panic with message "Failed to create log file"

#### Scenario: Tokio runtime fails to initialize
- **WHEN** the tokio runtime cannot be created
- **THEN** the system SHALL panic with message "Failed to create tokio runtime"

#### Scenario: GTK display unavailable
- **WHEN** no display is available for the GTK application
- **THEN** the system SHALL panic with message "Could not get default display"

### Requirement: Compile-time constant regex patterns MUST document intent

Regex patterns defined as compile-time constants in `lazy_static!` or equivalent SHALL use `expect()` with descriptive messages rather than `unwrap()` to document that the pattern is intentionally hardcoded and tested.

#### Scenario: Invalid hardcoded regex
- **WHEN** a developer introduces an invalid regex pattern
- **THEN** the system SHALL panic at first use with message "invalid regex" identifying the pattern
