## ADDED Requirements

### Requirement: Minimize button in header
The composition guides window SHALL display a minimize button in the header bar, visually styled similar to standard OS window minimize buttons.

#### Scenario: Minimize button visible
- **WHEN** the composition guides panel is displayed
- **THEN** a minimize button appears in the header row to the right of the "Composition Guides" title

#### Scenario: Minimize button hover feedback
- **WHEN** the user hovers over the minimize button
- **THEN** the button provides visual hover feedback (e.g., background color change)

### Requirement: Clicking minimize collapses panel
The system SHALL collapse the composition guides panel to a minimized restore button when the user clicks the minimize button.

#### Scenario: Minimize the panel
- **WHEN** the user clicks the minimize button
- **THEN** the full composition guides panel hides
- **AND** a small restore button appears at the bottom of the Hearthstone window

### Requirement: Minimized restore button positioning
The minimized restore button SHALL be positioned at the bottom of the Hearthstone window, anchored to the same corner as the original panel.

#### Scenario: Restore button position follows game window
- **WHEN** the composition guides are minimized
- **AND** the Hearthstone window geometry changes
- **THEN** the restore button repositions to remain at the bottom-right of the game window

### Requirement: Restore button appearance
The minimized restore button SHALL be compact and clearly indicate it can restore the composition guides.

#### Scenario: Restore button displays identifier
- **WHEN** the composition guides are minimized
- **THEN** the restore button displays text or icon indicating "Composition Guides" (e.g., "Guides" or a recognizable icon)

#### Scenario: Restore button visual style
- **WHEN** the restore button is displayed
- **THEN** it matches the dark theme styling of the composition guides panel
- **AND** it has hover feedback when the user mouses over it

### Requirement: Clicking restore button shows full panel
The system SHALL restore the full composition guides panel when the user clicks the minimized restore button.

#### Scenario: Restore the panel
- **WHEN** the user clicks the restore button
- **THEN** the restore button hides
- **AND** the full composition guides panel appears in its original position

### Requirement: Minimized state tracking
The viewmodel SHALL track whether the panel is in minimized state, separate from hidden state.

#### Scenario: Minimized state persists during game
- **WHEN** the user minimizes the composition guides
- **AND** the game continues running
- **THEN** the panel remains minimized until the user restores it or the game session ends

#### Scenario: Minimized state does not affect visibility control
- **WHEN** the panel is minimized
- **AND** an external visibility toggle hides the overlay
- **THEN** when visibility is restored, the panel remains in minimized state

### Requirement: Initial state is not minimized
The composition guides panel SHALL start in expanded (not minimized) state when first shown.

#### Scenario: Fresh panel display
- **WHEN** a new Battlegrounds game starts
- **AND** composition guides are loaded and displayed
- **THEN** the panel appears in full expanded view, not minimized
