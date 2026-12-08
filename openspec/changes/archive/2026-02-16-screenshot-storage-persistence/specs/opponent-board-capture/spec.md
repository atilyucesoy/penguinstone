## MODIFIED Requirements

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
