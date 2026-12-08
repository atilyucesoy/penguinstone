## ADDED Requirements

### Requirement: Detect Hearthstone process running

The system SHALL detect when Hearthstone is running by scanning `/proc/*/cmdline` for processes containing "Hearthstone.exe" (case-insensitive).

#### Scenario: Hearthstone is running via Wine/Proton
- **WHEN** a process exists with cmdline containing "Hearthstone.exe"
- **THEN** the detector SHALL report HearthstoneRunning state

#### Scenario: Hearthstone is not running
- **WHEN** no process exists with cmdline containing "Hearthstone.exe"
- **THEN** the detector SHALL report HearthstoneStopped state

#### Scenario: Detection handles inaccessible /proc entries
- **WHEN** a /proc/PID/cmdline file cannot be read (permission denied)
- **THEN** the detector SHALL skip that process and continue scanning


### Requirement: Poll for process status periodically

The system SHALL poll for Hearthstone process status at a configurable interval (default: 2 seconds).

#### Scenario: Initial poll on startup
- **WHEN** the WindowDetector service starts
- **THEN** it SHALL immediately check for Hearthstone process and emit initial state

#### Scenario: Continuous polling
- **WHEN** the detector is running
- **THEN** it SHALL re-check process status every poll interval


### Requirement: Emit state change events only

The system SHALL only emit events when the Hearthstone running state changes, not on every poll.

#### Scenario: State changes from stopped to running
- **WHEN** Hearthstone was not detected but is now detected
- **THEN** the detector SHALL emit a HearthstoneRunning event

#### Scenario: State changes from running to stopped
- **WHEN** Hearthstone was detected but is no longer detected
- **THEN** the detector SHALL emit a HearthstoneStopped event

#### Scenario: State remains unchanged
- **WHEN** Hearthstone running state is same as previous poll
- **THEN** the detector SHALL NOT emit any event


### Requirement: Control overlay visibility based on Hearthstone state

The system SHALL show the overlay window when Hearthstone is running and hide it when Hearthstone stops.

#### Scenario: Show overlay when Hearthstone starts
- **WHEN** HearthstoneRunning event is received
- **THEN** the overlay window SHALL become visible

#### Scenario: Hide overlay when Hearthstone stops
- **WHEN** HearthstoneStopped event is received
- **THEN** the overlay window SHALL become hidden

#### Scenario: Overlay initially hidden until Hearthstone detected
- **WHEN** the tracker starts and Hearthstone is not running
- **THEN** the overlay window SHALL remain hidden until Hearthstone is detected
