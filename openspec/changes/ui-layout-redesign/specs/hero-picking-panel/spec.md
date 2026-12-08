## MODIFIED Requirements

### Requirement: Hero guide panel positioning
The hero guide panel SHALL be positioned on the right side of the game window, sharing position with the composition guide.

#### Scenario: Panel position during hero selection
- **WHEN** hero selection phase is active
- **AND** hero guide is the active guide
- **THEN** the hero guide panel appears on the RIGHT side of the game window

#### Scenario: Panel position after hero selection
- **WHEN** hero selection has completed
- **AND** user switches to hero guide via toggle button
- **THEN** the hero guide panel appears on the RIGHT side of the game window

#### Scenario: Respect overlay geometry
- **WHEN** the overlay has specific window geometry
- **THEN** the hero guide panel stays within the overlay bounds on the right side

### Requirement: Hero guide visibility control
The hero guide panel visibility SHALL be controlled by the guide toggle buttons.

#### Scenario: Panel visible when HG button active
- **WHEN** the "HG" toggle button is active
- **AND** hero guide has content to display
- **THEN** the hero guide panel is visible

#### Scenario: Panel hidden when CG button active
- **WHEN** the "CG" toggle button is active
- **THEN** the hero guide panel is hidden (composition guide is shown instead)

### Requirement: Hero guide content persistence
The hero guide SHALL retain content after hero selection completes for reference during gameplay.

#### Scenario: Content persists after selection
- **WHEN** hero selection phase completes
- **AND** user had selected a hero
- **THEN** the hero guide panel SHALL continue displaying the selected hero's guide information
- **AND** the guide text SHALL indicate which hero was selected

#### Scenario: Guide available via toggle
- **WHEN** gameplay is in recruit or combat phase
- **AND** user clicks the "HG" toggle button
- **THEN** the hero guide panel SHALL display the selected hero's guide information

## ADDED Requirements

### Requirement: Hero guide title update
The hero guide panel header SHALL display "Hero Guide" instead of "Hero Stats".

#### Scenario: Header text
- **WHEN** the hero guide panel is displayed
- **THEN** the header SHALL read "Hero Guide"

### Requirement: Selected hero indicator
The hero guide SHALL visually indicate which hero was selected after hero selection completes.

#### Scenario: Selection indicator displayed
- **WHEN** hero selection has completed
- **AND** the hero guide is visible
- **THEN** the selected hero SHALL be visually distinguished (e.g., highlighted or marked)
