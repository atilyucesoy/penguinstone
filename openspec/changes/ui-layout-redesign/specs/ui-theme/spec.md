## ADDED Requirements

### Requirement: Centralized color definitions
The system SHALL define all UI colors in a centralized theme module to ensure consistency across components.

#### Scenario: Panel background colors use theme
- **WHEN** any overlay panel is rendered
- **THEN** the panel background color SHALL be retrieved from the theme module
- **AND** all panels SHALL use the same primary background color

#### Scenario: Text colors use theme
- **WHEN** text is rendered in any overlay component
- **THEN** primary, secondary, and muted text colors SHALL be retrieved from the theme module

#### Scenario: Tier colors use theme
- **WHEN** a tier indicator (S, A, B, C, D) is displayed
- **THEN** the tier color SHALL be retrieved from the theme module
- **AND** tier colors SHALL be consistent across hero guide and composition guide

### Requirement: Common CSS classes
The system SHALL provide reusable CSS classes for common UI patterns.

#### Scenario: Panel container styling
- **WHEN** a panel container is created
- **THEN** it SHALL use the `.tracker-panel` CSS class
- **AND** the class SHALL apply consistent border-radius, padding, and background

#### Scenario: Header styling
- **WHEN** a panel header is created
- **THEN** it SHALL use the `.tracker-header` CSS class
- **AND** the class SHALL apply consistent font size, weight, and color

#### Scenario: Button styling
- **WHEN** an interactive button is created
- **THEN** it SHALL use the `.tracker-button` CSS class
- **AND** the class SHALL provide hover and active states

### Requirement: Tier color CSS classes
The system SHALL provide CSS classes for each tier rating.

#### Scenario: S-tier class
- **WHEN** `.tier-s` class is applied to an element
- **THEN** the text color SHALL be gold (#ffd700)

#### Scenario: A-tier class
- **WHEN** `.tier-a` class is applied to an element
- **THEN** the text color SHALL be green (#44ff44)

#### Scenario: B-tier class
- **WHEN** `.tier-b` class is applied to an element
- **THEN** the text color SHALL be blue (#4488ff)

#### Scenario: C-tier class
- **WHEN** `.tier-c` class is applied to an element
- **THEN** the text color SHALL be orange (#ff9944)

#### Scenario: D-tier class
- **WHEN** `.tier-d` class is applied to an element
- **THEN** the text color SHALL be red (#ff4444)

### Requirement: Difficulty color CSS classes
The system SHALL provide CSS classes for difficulty indicators.

#### Scenario: Easy difficulty class
- **WHEN** `.difficulty-easy` class is applied to an element
- **THEN** the text color SHALL be green with a subtle green background

#### Scenario: Medium difficulty class
- **WHEN** `.difficulty-medium` class is applied to an element
- **THEN** the text color SHALL be orange with a subtle orange background

#### Scenario: Hard difficulty class
- **WHEN** `.difficulty-hard` class is applied to an element
- **THEN** the text color SHALL be red with a subtle red background

### Requirement: Theme application at startup
The system SHALL load and apply the global theme CSS when the application starts.

#### Scenario: Global CSS loaded
- **WHEN** the overlay UI initializes
- **THEN** the global theme CSS SHALL be registered with the display's style provider
- **AND** all subsequent windows SHALL inherit the theme styles
