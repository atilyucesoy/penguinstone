## ADDED Requirements

### Requirement: Discover newest log session folder

The system SHALL scan known Hearthstone installation paths for log session folders matching the pattern `Hearthstone_*` and return the path to `Power.log` in the most recently modified folder.

#### Scenario: Multiple session folders exist
- **WHEN** the Logs directory contains multiple `Hearthstone_*` folders
- **THEN** the system SHALL return the path to `Power.log` in the folder with the most recent modification time

#### Scenario: Single session folder exists
- **WHEN** the Logs directory contains exactly one `Hearthstone_*` folder
- **THEN** the system SHALL return the path to `Power.log` in that folder

#### Scenario: No session folders exist
- **WHEN** the Logs directory exists but contains no `Hearthstone_*` folders
- **THEN** the system SHALL return a path to `Power.log` in the base Logs directory

### Requirement: Support multiple installation paths

The system SHALL check multiple known Hearthstone installation paths in priority order:
1. Bottles (Flatpak): `~/.var/app/com.usebottles.bottles/data/bottles/bottles/Blizz/drive_c/Program Files (x86)/Hearthstone/Logs/`
2. Steam/Proton: `~/.local/share/Steam/steamapps/compatdata/477160/pfx/drive_c/users/steamuser/AppData/Local/Blizzard/Hearthstone/Logs/`

#### Scenario: Bottles installation exists
- **WHEN** the Bottles Logs directory exists and contains session folders
- **THEN** the system SHALL use the Bottles path

#### Scenario: Only Steam/Proton installation exists
- **WHEN** the Bottles Logs directory does not exist
- **AND** the Steam/Proton Logs directory exists
- **THEN** the system SHALL use the Steam/Proton path

#### Scenario: No installation found
- **WHEN** neither Bottles nor Steam/Proton Logs directories exist
- **THEN** the system SHALL return the Steam/Proton path as fallback (for waiting on file creation)

### Requirement: Handle filesystem errors gracefully

The system SHALL handle permission errors and missing directories without crashing.

#### Scenario: Permission denied on directory
- **WHEN** the system cannot read a Logs directory due to permissions
- **THEN** the system SHALL log a warning and try the next installation path

#### Scenario: Directory read error
- **WHEN** an I/O error occurs while scanning for session folders
- **THEN** the system SHALL log the error and return a fallback path
