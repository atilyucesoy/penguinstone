## ADDED Requirements

### Requirement: Panel implementation
SessionPanel SHALL implement the `Panel` trait, providing `widget()`, `set_visible(bool)`, and `update()` methods.

#### Scenario: Panel trait compliance
- **WHEN** SessionPanel is instantiated
- **THEN** it can be used as a `Box<dyn Panel>`
- **THEN** widget() returns a valid GtkWidget

### Requirement: Display session statistics
The SessionPanel SHALL display: games played count, average placement (1 decimal), top 4 rate as percentage, and first place count.

#### Scenario: Rendering statistics
- **WHEN** session has 10 games, avg 3.2, top4 70%, 2 wins
- **THEN** panel displays "Games: 10"
- **THEN** panel displays "Avg: 3.2"
- **THEN** panel displays "Top 4: 70%"
- **THEN** panel displays "1st: 2"

#### Scenario: No games played
- **WHEN** session has 0 games
- **THEN** panel displays "Games: 0"
- **THEN** panel displays "Avg: --"
- **THEN** panel displays "Top 4: --"
- **THEN** panel displays "1st: 0"

### Requirement: Panel positioning
The SessionPanel SHALL be positioned at the bottom-left corner of the game window overlay.

#### Scenario: Panel position
- **WHEN** the overlay is displayed
- **THEN** SessionPanel appears at PanelPosition::BottomLeft

### Requirement: Panel styling
The SessionPanel SHALL use CSS styling consistent with other panels: semi-transparent dark background, light text, rounded corners.

#### Scenario: Visual consistency
- **WHEN** SessionPanel is rendered
- **THEN** it has the same visual style as TurnCounterPanel

### Requirement: Real-time updates
The SessionPanel SHALL update its display when the SessionViewModel changes, using a polling mechanism (every 250ms) consistent with other panels.

#### Scenario: Update after game end
- **WHEN** a game ends and SessionViewModel is updated
- **THEN** the panel reflects the new statistics within 250ms

### Requirement: Visibility control
The SessionPanel SHALL respect the SessionViewModel's visibility state, hiding when `is_visible` is false.

#### Scenario: Hide panel
- **WHEN** SessionViewModel.set_visible(false) is called
- **THEN** the panel is hidden from the overlay

#### Scenario: Show panel
- **WHEN** SessionViewModel.set_visible(true) is called
- **THEN** the panel becomes visible on the overlay
