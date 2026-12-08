## ADDED Requirements

### Requirement: Hero picking panel visibility
The system SHALL show the hero picking panel only during hero selection phase.

#### Scenario: Panel appears during hero selection
- **WHEN** HeroSelectionStarted event is received
- **AND** hero choices are available
- **THEN** the hero picking panel becomes visible

#### Scenario: Panel hides after hero selection
- **WHEN** HeroSelectionComplete event is received
- **THEN** the hero picking panel is hidden

#### Scenario: Panel hidden during other phases
- **WHEN** the game is in recruit or combat phase
- **THEN** the hero picking panel remains hidden

### Requirement: Display hero statistics
The system SHALL display tier, average placement, and pick rate for each hero choice.

#### Scenario: Show tier rating
- **WHEN** hero stats are loaded from API
- **THEN** each hero displays its tier rating (S, A, B, C, or D)

#### Scenario: Show average placement
- **WHEN** hero stats are loaded from API
- **THEN** each hero displays its average placement (e.g., "3.8 avg")

#### Scenario: Show pick rate
- **WHEN** hero stats are loaded from API
- **THEN** each hero displays its pick rate percentage

### Requirement: Tier color coding
The system SHALL visually distinguish tiers using colors.

#### Scenario: S-tier coloring
- **WHEN** a hero has tier S
- **THEN** the tier indicator uses gold/yellow color

#### Scenario: A-tier coloring
- **WHEN** a hero has tier A
- **THEN** the tier indicator uses green color

#### Scenario: B-tier coloring
- **WHEN** a hero has tier B
- **THEN** the tier indicator uses blue color

#### Scenario: C-tier coloring
- **WHEN** a hero has tier C
- **THEN** the tier indicator uses orange color

#### Scenario: D-tier coloring
- **WHEN** a hero has tier D
- **THEN** the tier indicator uses red color

### Requirement: Sort heroes by ranking
The system SHALL sort displayed heroes by their statistical ranking.

#### Scenario: Sort by average placement
- **WHEN** hero stats are displayed
- **THEN** heroes are sorted from best (lowest avg placement) to worst

#### Scenario: Handle equal rankings
- **WHEN** multiple heroes have the same average placement
- **THEN** secondary sort uses tier, then pick rate

### Requirement: Loading state display
The system SHALL indicate when hero stats are being fetched.

#### Scenario: Show loading indicator
- **WHEN** hero choices are available
- **AND** API request is in progress
- **THEN** the panel shows a loading indicator

#### Scenario: Replace loading with stats
- **WHEN** API request completes successfully
- **THEN** the loading indicator is replaced with hero stats

### Requirement: Error state display
The system SHALL gracefully handle API errors.

#### Scenario: Show error message
- **WHEN** the API request fails
- **THEN** the panel displays an error message (e.g., "Stats unavailable")

#### Scenario: Show fallback content
- **WHEN** premium stats are unavailable
- **AND** basic hero guides are available
- **THEN** the panel displays guide text instead of statistics

### Requirement: Hero name display
The system SHALL display human-readable hero names.

#### Scenario: Show localized hero name
- **WHEN** hero stats are displayed
- **THEN** each hero shows its localized name from the card database

#### Scenario: Fallback to card ID
- **WHEN** localized name is not available
- **THEN** the hero CardID is displayed as fallback

### Requirement: Panel positioning
The system SHALL position the hero picking panel relative to other overlay panels.

#### Scenario: Stack below turn counter
- **WHEN** both turn counter and hero picking panels are visible
- **THEN** the hero picking panel appears below the turn counter

#### Scenario: Respect overlay geometry
- **WHEN** the overlay has specific window geometry
- **THEN** the hero picking panel stays within the overlay bounds

### Requirement: Click-through behavior
The system SHALL maintain click-through behavior for the hero picking panel.

#### Scenario: Clicks pass through panel
- **WHEN** user clicks on the hero picking panel area
- **THEN** the click passes through to the game window underneath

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
