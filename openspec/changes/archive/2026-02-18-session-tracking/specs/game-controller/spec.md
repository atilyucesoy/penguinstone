## MODIFIED Requirements

### Requirement: StateChange enum variants

The `StateChange` enum SHALL include the following variants to represent all UI-relevant state transitions:

#### Scenario: StateChange variant coverage
- **WHEN** any game event requires UI notification
- **THEN** one of these variants MUST be used:
  - `GameStarted` - new game detected
  - `GameEnded { placement: Option<i32>, hero_card_id: Option<String>, duration_secs: Option<u64> }` - game over with result data
  - `TurnAdvanced(u32)` - BG turn number changed
  - `HeroSelectionStarted` - hero pick phase began
  - `RecruitStarted` - recruit/shop phase began
  - `CombatStarted { next_opponent_id: Option<i32> }` - combat phase began
  - `HeroChoicesAvailable { choices: Vec<HeroChoice> }` - heroes offered for selection
  - `HeroSelected { entity_id: u32, card_id: String }` - hero was picked
  - `OpponentListUpdated { player_numbers: Vec<i32>, player_names: HashMap<i32, String> }` - leaderboard changed
  - `LocalPlayerIdentified { entity_id: i32, account_hi: u64, account_lo: u64 }` - local player found
  - `PlayerHealthChanged { player_number: i32, health: i32 }` - player took damage or gained armor

## ADDED Requirements

### Requirement: Track game start time
The GameController SHALL record the timestamp when a game starts (on CreateGame event) for calculating game duration.

#### Scenario: Game start time recorded
- **WHEN** GameController receives `LogEvent::CreateGame`
- **THEN** the current system time is stored as `game_started_at`

### Requirement: Include hero and duration in GameEnded
The GameController SHALL populate `hero_card_id` and `duration_secs` in `StateChange::GameEnded` when the game ends.

#### Scenario: GameEnded with full data
- **WHEN** game ends after 15 minutes with local player using hero "BG_Hero_Hooktusk"
- **THEN** `StateChange::GameEnded` contains `hero_card_id: Some("BG_Hero_Hooktusk")`
- **THEN** `StateChange::GameEnded` contains `duration_secs: Some(900)`

#### Scenario: GameEnded with missing hero (catchup scenario)
- **WHEN** game ends but hero was never linked to local player
- **THEN** `StateChange::GameEnded` contains `hero_card_id: None`

#### Scenario: GameEnded with missing duration (catchup scenario)
- **WHEN** game ends but game_started_at was not captured (tracker started mid-game)
- **THEN** `StateChange::GameEnded` contains `duration_secs: None`
