## ADDED Requirements

### Requirement: Toggle button visible in opponents panel header
The opponents panel SHALL display a clickable "OP" toggle button in its header row.

#### Scenario: Button visible when panel is shown
- **WHEN** the opponents panel is visible during a game
- **THEN** an "OP" toggle button is displayed at the top of the panel
- **AND** the button uses the same visual styling as HG/CG buttons (control-bar-button class)

### Requirement: Toggle button shows panel visibility state
The "OP" toggle button SHALL indicate whether the opponents list is currently visible or hidden.

#### Scenario: Button shows active state when panel content is visible
- **WHEN** the opponents list content is visible
- **THEN** the "OP" button has the "active" CSS class (highlighted styling)

#### Scenario: Button shows inactive state when panel content is hidden
- **WHEN** the opponents list content is hidden
- **THEN** the "OP" button does NOT have the "active" CSS class (dimmed styling)

### Requirement: Clicking toggle hides opponents list content
Clicking the "OP" button when the list is visible SHALL hide the opponents list content.

#### Scenario: Click to hide
- **WHEN** user clicks the "OP" button while opponents list is visible
- **THEN** the opponents list content (header "Opponents" and all opponent rows) is hidden
- **AND** only the toggle button row remains visible
- **AND** the button loses its "active" CSS class

### Requirement: Clicking toggle shows opponents list content
Clicking the "OP" button when the list is hidden SHALL show the opponents list content.

#### Scenario: Click to show
- **WHEN** user clicks the "OP" button while opponents list is hidden
- **THEN** the opponents list content (header "Opponents" and all opponent rows) is shown
- **AND** the button gains the "active" CSS class

### Requirement: Panel starts with content visible
The opponents panel content SHALL be visible by default when a game starts.

#### Scenario: Default state at game start
- **WHEN** a Battlegrounds game starts
- **THEN** the opponents panel is shown with content visible
- **AND** the "OP" button has the "active" CSS class

### Requirement: Collapsed panel remains positioned
When collapsed, the toggle button bar SHALL remain at the same screen position as the full panel.

#### Scenario: Position preserved when collapsed
- **WHEN** user collapses the opponents panel
- **THEN** the toggle button bar stays at the top-left position
- **AND** user can click to expand without moving the mouse to a different location
