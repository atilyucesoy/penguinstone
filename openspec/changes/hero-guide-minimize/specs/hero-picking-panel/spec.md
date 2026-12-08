## MODIFIED Requirements

### Requirement: Hero picking panel visibility
The system SHALL show the hero picking panel only during hero selection phase.

#### Scenario: Panel appears during hero selection
- **WHEN** HeroSelectionStarted event is received
- **AND** hero choices are available
- **THEN** the hero picking panel becomes visible
- **AND** it shows either the main panel or restore button based on minimize state

#### Scenario: Panel hides after hero selection
- **WHEN** HeroSelectionComplete event is received
- **THEN** the hero picking panel is hidden (both main panel and restore button)

#### Scenario: Panel hidden during other phases
- **WHEN** the game is in recruit or combat phase
- **THEN** the hero picking panel remains hidden (both windows)

### Requirement: ViewModel state management
The system SHALL maintain panel state through a HeroPickingViewModel.

#### Scenario: Update heroes list
- **WHEN** HeroChoicesAvailable event is received
- **THEN** HeroPickingViewModel updates its hero list

#### Scenario: Update stats for heroes
- **WHEN** API returns hero statistics
- **THEN** HeroPickingViewModel updates stats for each hero

#### Scenario: Reset state on new game
- **WHEN** a new game starts
- **THEN** HeroPickingViewModel clears previous hero choices and stats
- **AND** resets minimized state to false

#### Scenario: Minimize state tracking
- **WHEN** the user minimizes the panel
- **THEN** HeroPickingViewModel stores the minimized state
- **AND** provides is_minimized(), minimize(), and restore() methods

## ADDED Requirements

### Requirement: Header row with minimize button
The system SHALL display a header row with title and minimize button.

#### Scenario: Header layout
- **WHEN** the hero picking panel is displayed
- **THEN** the header shows "Hero Stats" title on the left
- **AND** a minimize button (minus sign) on the right

### Requirement: Standalone window architecture
The system SHALL use a standalone window instead of embedded panel.

#### Scenario: Window creation
- **WHEN** the hero picking window is initialized
- **THEN** it creates a GTK Window with layer-shell support
- **AND** it does not implement the Panel trait

#### Scenario: Window positioning
- **WHEN** the hero picking window is displayed
- **THEN** it appears at top-left of the screen
- **AND** it uses layer-shell anchors for positioning
