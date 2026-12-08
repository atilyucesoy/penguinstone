## ADDED Requirements

### Requirement: Composition guides panel display
The system SHALL display a GTK4 panel showing composition guide information.

#### Scenario: Show panel with tier-grouped compositions
- **WHEN** the composition guides panel is visible
- **AND** composition data is loaded
- **THEN** compositions are displayed grouped by tier (S, A, B, C, D) with visual separation

#### Scenario: Display composition summary information
- **WHEN** a composition is shown in the panel
- **THEN** the display includes the composition name, tier badge, difficulty indicator, and primary tribe

#### Scenario: Color code tier badges
- **WHEN** displaying tier badges
- **THEN** tier S uses gold, tier A uses green, tier B uses blue, tier C uses orange, tier D uses red (matching hero picker conventions)

### Requirement: Composition guide details
The system SHALL display detailed guide information for each composition.

#### Scenario: Show how to play guide
- **WHEN** a composition entry is displayed
- **THEN** the how_to_play text is shown with card references highlighted

#### Scenario: Show when to commit guidance
- **WHEN** a composition entry is displayed
- **THEN** the when_to_commit text is shown to help players know when to transition

#### Scenario: Show core cards list
- **WHEN** a composition entry is displayed
- **THEN** core card names are listed (resolved from DBF IDs via card database)

### Requirement: Panel visibility control
The system SHALL allow users to toggle composition guides panel visibility.

#### Scenario: Toggle panel visibility
- **WHEN** the user triggers the composition guides toggle
- **THEN** the panel visibility state is inverted

#### Scenario: Panel hidden by default
- **WHEN** the application starts
- **THEN** the composition guides panel is hidden until explicitly shown

#### Scenario: Panel only visible during active BG game
- **WHEN** no Battlegrounds game is active
- **THEN** the composition guides panel remains hidden even if toggled

### Requirement: Card reference highlighting
The system SHALL highlight card references in guide text.

#### Scenario: Display card names with visual distinction
- **WHEN** guide text contains card references
- **THEN** card names are displayed with underline or color highlighting

#### Scenario: Strip card reference syntax
- **WHEN** displaying parsed guide text
- **THEN** the `[[` and `||DBF_ID]]` syntax is removed, showing only the card name

### Requirement: Panel loading states
The system SHALL display appropriate loading and error states.

#### Scenario: Show loading indicator
- **WHEN** composition guides are being fetched
- **THEN** the panel displays a loading indicator

#### Scenario: Show error state
- **WHEN** composition guide fetch fails
- **THEN** the panel displays an error message with retry option

#### Scenario: Show empty state
- **WHEN** no compositions are available
- **THEN** the panel displays an informative empty state message
