## ADDED Requirements

### Requirement: Minimize button in header
The system SHALL display a minimize button in the hero picking panel header.

#### Scenario: Minimize button visible
- **WHEN** the hero picking panel is displayed
- **THEN** a minimize button (minus sign) appears in the header row

#### Scenario: Minimize button click
- **WHEN** the user clicks the minimize button
- **THEN** the main hero panel is hidden
- **AND** the restore button window becomes visible

### Requirement: Restore button window
The system SHALL display a small restore button window when the panel is minimized.

#### Scenario: Restore button appearance
- **WHEN** the hero panel is minimized
- **THEN** a small restore button window appears at the top-left of the screen
- **AND** the window displays an icon and "Heroes" text

#### Scenario: Restore button click
- **WHEN** the user clicks the restore button
- **THEN** the restore button window is hidden
- **AND** the main hero panel becomes visible

### Requirement: Minimize state management
The system SHALL maintain minimize state in the HeroPickingViewModel.

#### Scenario: Initial state
- **WHEN** the hero picking panel is first created
- **THEN** the minimized state is false (panel expanded)

#### Scenario: Minimize state toggle
- **WHEN** minimize() is called on the viewmodel
- **THEN** the minimized state becomes true

#### Scenario: Restore state toggle
- **WHEN** restore() is called on the viewmodel
- **THEN** the minimized state becomes false

### Requirement: Visibility coordination
The system SHALL coordinate visibility between main panel and restore button based on minimize state.

#### Scenario: Show when not minimized
- **WHEN** show() is called on the hero panel
- **AND** the panel is not minimized
- **THEN** the main panel window is visible
- **AND** the restore button window is hidden

#### Scenario: Show when minimized
- **WHEN** show() is called on the hero panel
- **AND** the panel is minimized
- **THEN** the main panel window is hidden
- **AND** the restore button window is visible

#### Scenario: Hide both windows
- **WHEN** hide() is called on the hero panel
- **THEN** both the main panel and restore button windows are hidden

### Requirement: Layer shell window configuration
The system SHALL use layer-shell for proper Wayland overlay positioning.

#### Scenario: Main panel layer shell
- **WHEN** the main hero panel window is created
- **THEN** it uses Layer::Overlay
- **AND** it has namespace "battlegrounds-tracker-hero-picking"
- **AND** it is positioned at top-left with appropriate margins

#### Scenario: Restore button layer shell
- **WHEN** the restore button window is created
- **THEN** it uses Layer::Overlay
- **AND** it has namespace "battlegrounds-tracker-hero-picking-minimized"
- **AND** it is positioned at top-left with appropriate margins
