## ADDED Requirements

### Requirement: Test coverage for GameState accessor methods
The test suite SHALL cover all public getter/setter methods on GameState to ensure they work correctly before refactoring.

#### Scenario: Entity accessor returns entity manager
- **WHEN** `entities()` is called on a GameState
- **THEN** a reference to the EntityManager is returned

#### Scenario: Entity mutable accessor allows modification
- **WHEN** `entities_mut()` is called and an entity is created
- **THEN** the entity persists in the GameState

#### Scenario: Game entity ID can be set and retrieved
- **WHEN** `set_game_entity_id(42)` is called
- **THEN** `game_entity_id()` returns `Some(42)`

#### Scenario: Local player ID can be set and retrieved
- **WHEN** `set_local_player_id(5)` is called
- **THEN** `local_player_id()` returns `Some(5)`

#### Scenario: Account IDs can be set and retrieved
- **WHEN** `set_account_ids(123, 456)` is called
- **THEN** `account_ids()` returns `Some((123, 456))`

#### Scenario: Account IDs returns None when not set
- **WHEN** account IDs have not been set
- **THEN** `account_ids()` returns `None`

### Requirement: Test coverage for local_player_mut method
The test suite SHALL verify that `local_player_mut()` returns a mutable reference to the local player.

#### Scenario: local_player_mut returns mutable reference when local player exists
- **WHEN** a player with `is_local=true` exists and `local_player_mut()` is called
- **THEN** a mutable reference to that player is returned and can be modified

#### Scenario: local_player_mut returns None when no local player
- **WHEN** no player has `is_local=true`
- **THEN** `local_player_mut()` returns `None`

### Requirement: Test coverage for player_by_number_mut method
The test suite SHALL verify that `player_by_number_mut()` correctly finds players by their stable player number.

#### Scenario: player_by_number_mut returns mutable reference for existing player
- **WHEN** a player with `player_number=3` exists and `player_by_number_mut(3)` is called
- **THEN** a mutable reference to that player is returned

#### Scenario: player_by_number_mut returns None for non-existent player
- **WHEN** no player has the requested player_number
- **THEN** `player_by_number_mut()` returns `None`

### Requirement: Test coverage for merge_player logic
The test suite SHALL verify all branches of the `merge_player()` deduplication logic.

#### Scenario: merge_player prefers non-zero entity_id
- **WHEN** merging a player with `entity_id=100` into one with `entity_id=0`
- **THEN** the merged player has `entity_id=100`

#### Scenario: merge_player prefers valid player_number (1-8) over invalid
- **WHEN** merging a player with `player_number=5` into one with `player_number=152` (entity ID)
- **THEN** the merged player has `player_number=5`

#### Scenario: merge_player does not overwrite valid player_number
- **WHEN** merging a player with `player_number=3` into one with `player_number=5`
- **THEN** the merged player keeps `player_number=5` (existing valid wins)

#### Scenario: merge_player sets hero_entity_id if not present
- **WHEN** merging a player with `hero_entity_id=Some(200)` into one with `hero_entity_id=None`
- **THEN** the merged player has `hero_entity_id=Some(200)`

#### Scenario: merge_player does not overwrite existing hero_entity_id
- **WHEN** merging a player with `hero_entity_id=Some(300)` into one with `hero_entity_id=Some(200)`
- **THEN** the merged player keeps `hero_entity_id=Some(200)`

#### Scenario: merge_player sets hero_card_id if not present
- **WHEN** merging a player with `hero_card_id=Some("HERO_01")` into one with `hero_card_id=None`
- **THEN** the merged player has `hero_card_id=Some("HERO_01")`

#### Scenario: merge_player prefers real names over placeholders
- **WHEN** merging a player with `name="Kripp"` into one with `name="Player 5"`
- **THEN** the merged player has `name="Kripp"`

#### Scenario: merge_player does not overwrite real names
- **WHEN** merging a player with `name="Dog"` into one with `name="Kripp"`
- **THEN** the merged player keeps `name="Kripp"`

#### Scenario: merge_player updates leaderboard_place if new is non-zero
- **WHEN** merging a player with `leaderboard_place=3` into one with `leaderboard_place=0`
- **THEN** the merged player has `leaderboard_place=3`

#### Scenario: merge_player propagates is_local flag
- **WHEN** merging a player with `is_local=true` into one with `is_local=false`
- **THEN** the merged player has `is_local=true`

### Requirement: Test coverage for opponent_names method
The test suite SHALL verify that `opponent_names()` returns a deduplicated map of opponent player numbers to names.

#### Scenario: opponent_names excludes local player
- **WHEN** state has a local player and opponents
- **THEN** `opponent_names()` excludes the local player

#### Scenario: opponent_names excludes invalid player numbers
- **WHEN** state has players with `player_number > 8`
- **THEN** those players are excluded from the result

#### Scenario: opponent_names deduplicates by preferring hero_entity_id
- **WHEN** two players have the same player_number but one has `hero_entity_id`
- **THEN** the name from the player with `hero_entity_id` is returned

### Requirement: Test coverage threshold
The test suite SHALL achieve at least 80% line coverage on `src/core/game_state.rs`.

#### Scenario: Coverage meets threshold after adding tests
- **WHEN** `cargo tarpaulin --lib` is run after adding all tests
- **THEN** game_state.rs shows at least 80% coverage (118+/147 lines)
