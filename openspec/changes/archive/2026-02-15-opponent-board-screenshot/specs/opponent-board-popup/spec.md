## ADDED Requirements

### Requirement: Display opponent board popup
The system SHALL display a popup overlay showing the opponent's last captured board screenshot when hovering over an opponent portrait.

#### Scenario: Popup shown on hover enter
- **WHEN** a HoverEnter event is received for an opponent
- **AND** a screenshot exists for that opponent
- **THEN** the system SHALL display a popup overlay containing the screenshot image

#### Scenario: Popup hidden on hover leave
- **WHEN** a HoverLeave event is received
- **THEN** the system SHALL hide the popup overlay

### Requirement: Position popup near cursor
The system SHALL position the popup overlay near the hovered opponent portrait, avoiding overlap with the portrait itself.

#### Scenario: Popup positioned to the right
- **WHEN** the popup is displayed
- **THEN** the system SHALL position it to the right of the opponent portrait region with a small offset

#### Scenario: Popup within screen bounds
- **WHEN** the popup would extend beyond screen edges
- **THEN** the system SHALL adjust the position to keep the popup fully visible

### Requirement: Handle missing screenshots
The system SHALL gracefully handle cases where no screenshot is available for the hovered opponent.

#### Scenario: No screenshot available
- **WHEN** a HoverEnter event is received
- **AND** no screenshot exists for that opponent
- **THEN** the system SHALL display a placeholder message "No board captured yet"

### Requirement: Popup overlay is not click-through
The popup overlay SHALL receive input events (unlike the main tracker overlay) so it can be dismissed or interacted with.

#### Scenario: Popup receives mouse events
- **WHEN** the popup is displayed
- **THEN** the popup window SHALL have an input region covering its content area

### Requirement: Popup updates when opponent screenshot changes
The system SHALL update the displayed screenshot if a new capture occurs while the popup is visible.

#### Scenario: Screenshot updated while popup visible
- **WHEN** the popup is showing an opponent's board
- **AND** a new screenshot is captured for that same opponent
- **THEN** the system SHALL update the popup to show the new screenshot

### Requirement: Show opponent information in popup
The popup SHALL display the opponent's name alongside the board screenshot for identification.

#### Scenario: Opponent name displayed
- **WHEN** the popup is shown for an opponent
- **THEN** the popup SHALL include the opponent's display name from BgPlayer

#### Scenario: Turn information displayed
- **WHEN** the popup is shown
- **THEN** the popup SHALL indicate which turn the screenshot was captured (e.g., "Last seen: Turn 5")
