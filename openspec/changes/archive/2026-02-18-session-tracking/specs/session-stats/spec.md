## ADDED Requirements

### Requirement: SessionViewModel state
The SessionViewModel SHALL track: `games_played` (u32), `total_placement` (u32), `top4_count` (u32), `first_place_count` (u32), and `current_session_id` (i64).

#### Scenario: Initial state
- **WHEN** SessionViewModel is created with an empty session
- **THEN** games_played is 0
- **THEN** total_placement is 0
- **THEN** top4_count is 0
- **THEN** first_place_count is 0

#### Scenario: Loaded from database
- **WHEN** SessionViewModel is initialized with session statistics from database
- **THEN** all fields reflect the database values

### Requirement: Add game to session
The SessionViewModel SHALL provide an `add_game(placement: i32)` method that updates statistics in memory.

#### Scenario: Adding a first-place finish
- **WHEN** add_game(1) is called
- **THEN** games_played increments by 1
- **THEN** total_placement increases by 1
- **THEN** top4_count increments by 1
- **THEN** first_place_count increments by 1

#### Scenario: Adding a fifth-place finish
- **WHEN** add_game(5) is called
- **THEN** games_played increments by 1
- **THEN** total_placement increases by 5
- **THEN** top4_count does NOT change
- **THEN** first_place_count does NOT change

### Requirement: Calculate average placement
The SessionViewModel SHALL provide an `avg_placement() -> Option<f32>` method that returns the average placement, or None if no games played.

#### Scenario: Average with games
- **WHEN** total_placement is 15 and games_played is 5
- **THEN** avg_placement returns Some(3.0)

#### Scenario: Average with no games
- **WHEN** games_played is 0
- **THEN** avg_placement returns None

### Requirement: Calculate top 4 rate
The SessionViewModel SHALL provide a `top4_rate() -> Option<f32>` method that returns the percentage (0.0-100.0) of games finishing in top 4, or None if no games played.

#### Scenario: Top 4 rate calculation
- **WHEN** top4_count is 3 and games_played is 4
- **THEN** top4_rate returns Some(75.0)

#### Scenario: Top 4 rate with no games
- **WHEN** games_played is 0
- **THEN** top4_rate returns None

### Requirement: Reset session
The SessionViewModel SHALL provide a `reset_session(new_session_id: i64)` method that clears all statistics and sets the new session ID.

#### Scenario: Resetting session
- **WHEN** reset_session is called with session_id 5
- **THEN** games_played is 0
- **THEN** total_placement is 0
- **THEN** top4_count is 0
- **THEN** first_place_count is 0
- **THEN** current_session_id is 5

### Requirement: Visibility state
The SessionViewModel SHALL track visibility with `is_visible: bool`, defaulting to true. It SHALL provide `set_visible(bool)` and `is_visible() -> bool` methods.

#### Scenario: Default visibility
- **WHEN** SessionViewModel is created
- **THEN** is_visible returns true

#### Scenario: Hide session panel
- **WHEN** set_visible(false) is called
- **THEN** is_visible returns false
