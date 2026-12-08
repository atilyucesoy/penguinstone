## ADDED Requirements

### Requirement: Log file location
The system SHALL write its log file to `~/bglnx-tracker/logs/tracker.log`, where `~` is resolved from the `$HOME` environment variable. If the directory does not exist, it SHALL be created at startup.

#### Scenario: Default log location
- **WHEN** the tracker starts and `$HOME` is `/home/user`
- **THEN** logs are written to `/home/user/bglnx-tracker/logs/tracker.log`

#### Scenario: Log directory does not exist
- **WHEN** the tracker starts and `~/bglnx-tracker/logs/` does not exist
- **THEN** the directory is created
- **THEN** the log file is created and written to

#### Scenario: HOME not set
- **WHEN** the `$HOME` environment variable is not set
- **THEN** the system falls back to `/home` as the base path
- **THEN** logs are attempted at `/home/bglnx-tracker/logs/tracker.log`

#### Scenario: AppImage launch from arbitrary directory
- **WHEN** the tracker is launched as an AppImage from `/tmp`
- **THEN** logs are still written to `~/bglnx-tracker/logs/tracker.log`
- **THEN** no files are created in the current working directory
