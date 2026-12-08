## ADDED Requirements

### Requirement: Track next opponent player ID
The system SHALL parse `NEXT_OPPONENT_PLAYER_ID` tag changes from the Power.log and track which opponent the player is about to face in combat.

#### Scenario: Opponent ID parsed at combat matchup
- **WHEN** a `TAG_CHANGE` with `tag=NEXT_OPPONENT_PLAYER_ID` is received
- **THEN** the system SHALL store the value as the current opponent's player ID

#### Scenario: Opponent ID available before combat
- **WHEN** the game phase transitions to Combat
- **THEN** the system SHALL have the current opponent player ID available from prior tag changes

### Requirement: Calculate opponent board region
The system SHALL calculate the screen region containing the opponent's board based on the Hearthstone window geometry, using percentage-based coordinates that scale with resolution.

#### Scenario: Region calculation at 1080p
- **WHEN** the Hearthstone window is 1920x1080 pixels
- **THEN** the system SHALL calculate opponent board region using reference coordinates scaled to 100%

#### Scenario: Region calculation at higher resolution
- **WHEN** the Hearthstone window is larger than 1920x1080 (e.g., 2560x1440 or 3840x2160)
- **THEN** the system SHALL scale the opponent board region proportionally

### Requirement: Capture opponent board at combat start
The system SHALL capture a screenshot of the opponent board region immediately when the game phase transitions to Combat.

#### Scenario: Successful capture at combat start
- **WHEN** the game phase changes from Recruit to Combat
- **AND** the Hearthstone window geometry is available
- **AND** the opponent player ID is known
- **THEN** the system SHALL capture a screenshot of the calculated opponent board region

#### Scenario: Capture with unavailable window
- **WHEN** the game phase changes to Combat
- **AND** the Hearthstone window geometry is NOT available
- **THEN** the system SHALL log a warning and skip the capture without crashing

### Requirement: Store screenshots by opponent
The system SHALL store captured screenshots in a temporary directory, indexed by opponent player ID, for the duration of the current game. The directory SHALL be identified by a game-derived timestamp, not the tracker startup time.

#### Scenario: Screenshot saved to filesystem
- **WHEN** a screenshot is successfully captured
- **THEN** the system SHALL save it to `/tmp/battlegrounds-tracker/screenshots/{game_id}/opponent_{player_id}.png`
- **AND** the `game_id` SHALL be derived from the log file timestamp of the CREATE_GAME event

#### Scenario: Overwrite existing screenshot
- **WHEN** a screenshot is captured for an opponent that already has a stored screenshot
- **THEN** the system SHALL overwrite the previous screenshot with the new one

### Requirement: Clean up screenshots on game end
The system SHALL delete all stored screenshots when the game ends normally, but SHALL NOT automatically delete screenshots on tracker crash or shutdown.

#### Scenario: Cleanup on game over
- **WHEN** the game phase transitions to GameOver via normal game end
- **THEN** the system SHALL delete the screenshot folder and all screenshots for that game

#### Scenario: Cleanup on new game
- **WHEN** a new game starts (CREATE_GAME event)
- **AND** screenshot storage exists from a previous game
- **THEN** the system SHALL NOT automatically delete the previous game's screenshots
- **AND** stale folder cleanup SHALL handle removal after 24 hours

#### Scenario: No cleanup on tracker shutdown
- **WHEN** the tracker shuts down or crashes
- **AND** a game is in progress with screenshots
- **THEN** the system SHALL NOT delete the screenshot folder
- **AND** screenshots SHALL be available for recovery on next tracker start
