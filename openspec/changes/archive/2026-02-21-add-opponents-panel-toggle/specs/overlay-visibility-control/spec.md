## ADDED Requirements

### Requirement: Opponents panel toggle state reset on game start
When a new Battlegrounds game starts, the opponents panel toggle state SHALL reset to visible.

#### Scenario: New game resets toggle state
- **WHEN** a new Battlegrounds game starts
- **THEN** the opponents panel visibility is reset to visible (expanded)
- **AND** the toggle button shows active state
- **AND** any previous collapsed state from the prior game is not preserved
