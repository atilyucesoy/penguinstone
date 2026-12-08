## ADDED Requirements

### Requirement: Detect Hearthstone window geometry via X11

The system SHALL detect the Hearthstone window's position and dimensions by querying X11/XWayland. The geometry includes x position, y position, width, and height in screen coordinates.

#### Scenario: Hearthstone window found on X11
- **WHEN** Hearthstone is running under Wine/Proton
- **AND** X11/XWayland connection is available
- **THEN** system SHALL return the window's geometry (x, y, width, height)

#### Scenario: No Hearthstone window found
- **WHEN** Hearthstone process is running but no matching X11 window exists
- **THEN** system SHALL return None for geometry
- **AND** system SHALL continue polling for window appearance

#### Scenario: X11 connection unavailable
- **WHEN** X11/XWayland is not available (pure Wayland without XWayland)
- **THEN** system SHALL log a warning
- **AND** system SHALL return None for geometry
- **AND** system SHALL NOT crash or panic

### Requirement: Emit geometry change events

The system SHALL emit events when the Hearthstone window geometry changes, including position moves and size changes.

#### Scenario: Window geometry changes
- **WHEN** Hearthstone window moves or resizes
- **THEN** system SHALL emit a GeometryChanged event with new geometry
- **AND** system SHALL NOT emit duplicate events if geometry is unchanged

#### Scenario: Window appears
- **WHEN** Hearthstone window is first detected after process start
- **THEN** system SHALL emit initial geometry with the window's current position and size

#### Scenario: Window disappears
- **WHEN** Hearthstone window closes but process may still be running
- **THEN** system SHALL emit GeometryLost event
- **AND** overlay SHALL handle this gracefully

### Requirement: Poll for geometry updates

The system SHALL poll for window geometry changes at a configurable interval, defaulting to 500ms.

#### Scenario: Regular polling
- **WHEN** Hearthstone is running with detected geometry
- **THEN** system SHALL check geometry every poll interval
- **AND** system SHALL emit GeometryChanged only when values differ from previous poll

#### Scenario: Configurable poll interval
- **WHEN** system is configured with custom poll interval
- **THEN** system SHALL use the specified interval for geometry polling

### Requirement: Position overlay to match game window

The overlay window SHALL position itself to cover exactly the Hearthstone window area, not the entire screen.

#### Scenario: Overlay matches game geometry
- **WHEN** geometry is detected as (x=100, y=50, width=1920, height=1080)
- **THEN** overlay window SHALL be positioned at (100, 50)
- **AND** overlay window SHALL have size 1920x1080

#### Scenario: Overlay updates on geometry change
- **WHEN** GeometryChanged event is received with new position
- **THEN** overlay SHALL reposition to match new geometry
- **AND** repositioning SHALL complete within one frame (no visual glitch)

#### Scenario: Overlay on multi-monitor
- **WHEN** Hearthstone is on secondary monitor at position (1920, 0)
- **THEN** overlay SHALL appear on secondary monitor at correct position
- **AND** overlay SHALL NOT appear on primary monitor

### Requirement: Fallback to full-screen when geometry unavailable

The system SHALL fall back to full-screen overlay mode when window geometry cannot be detected.

#### Scenario: No X11 available
- **WHEN** X11/XWayland connection cannot be established
- **THEN** overlay SHALL use full-screen mode (anchor to all edges)
- **AND** user SHALL see a log message about fallback mode

#### Scenario: Geometry lost mid-session
- **WHEN** X11 connection drops or window cannot be found
- **THEN** overlay SHALL maintain last known geometry
- **AND** system SHALL attempt to reconnect/rediscover on next poll
