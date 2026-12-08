# Game Controller Specification

Core game state processing that transforms `LogEvent` into `Vec<StateChange>`, owning all game logic independent of UI.

## ADDED Requirements

### Requirement: Controller owns game state

The `GameController` struct SHALL own a `GameState` instance and provide immutable access via `state()` method. All game state mutations MUST occur through `process_event()`.

#### Scenario: State access
- **WHEN** caller invokes `controller.state()`
- **THEN** controller returns immutable reference to internal `GameState`

#### Scenario: State mutation encapsulation
- **WHEN** caller invokes `controller.process_event(event)`
- **THEN** controller mutates internal state and returns `Vec<StateChange>` without exposing mutable state

### Requirement: Process LogEvent and emit StateChange

The controller SHALL accept a `LogEvent` via `process_event()` and return a `Vec<StateChange>` representing all UI-relevant state transitions caused by that event.

#### Scenario: CreateGame event
- **WHEN** controller receives `LogEvent::CreateGame { game_entity_id }`
- **THEN** controller resets game state, sets game entity ID, and returns `[StateChange::GameStarted]` (unless in catchup mode)

#### Scenario: TagChange Turn event
- **WHEN** controller receives `LogEvent::TagChange` with `GameTag::Turn` and value differs from current turn
- **THEN** controller updates internal turn tracking (no StateChange emitted - raw turn is internal)

#### Scenario: TagChange Step=1 (hero selection)
- **WHEN** controller receives `LogEvent::TagChange` with `GameTag::Step` value 1 and phase is `None`
- **THEN** controller sets phase to `HeroSelection`, sets `bg_turn` to 1, and returns `[StateChange::HeroSelectionStarted, StateChange::TurnAdvanced(1)]`

#### Scenario: TagChange BoardVisualState=2 (combat start)
- **WHEN** controller receives `LogEvent::TagChange` with `GameTag::BoardVisualState` value 2 and phase is not `Combat`
- **THEN** controller sets phase to `Combat` and returns `[StateChange::CombatStarted { next_opponent_id }]`

#### Scenario: TagChange BoardVisualState=1 after combat (recruit)
- **WHEN** controller receives `LogEvent::TagChange` with `GameTag::BoardVisualState` value 1 and phase is `Combat`
- **THEN** controller increments `bg_turn`, sets phase to `Recruit`, and returns `[StateChange::TurnAdvanced(new_turn), StateChange::RecruitStarted]`

#### Scenario: TagChange BoardVisualState=1 after hero selection
- **WHEN** controller receives `LogEvent::TagChange` with `GameTag::BoardVisualState` value 1 and phase is `HeroSelection`
- **THEN** controller sets phase to `Recruit` and returns `[StateChange::RecruitStarted]` (turn stays at 1)

#### Scenario: TagChange PlayerLeaderboardPlace for local player (elimination)
- **WHEN** controller receives `LogEvent::TagChange` with `GameTag::PlayerLeaderboardPlace` value 5-8, the entity is local player's hero, phase is `Recruit` or `Combat`, and `bg_turn >= 5`
- **THEN** controller sets phase to `GameOver` and returns `[StateChange::GameEnded { placement: Some(value) }]` (unless in catchup mode)

#### Scenario: TagChange PlayerLeaderboardPlace for local player (winner)
- **WHEN** controller receives `LogEvent::TagChange` with `GameTag::PlayerLeaderboardPlace` value 1, the entity is local player's hero, phase is `Recruit` or `Combat`, and `bg_turn >= 5`
- **THEN** controller sets phase to `GameOver` and returns `[StateChange::GameEnded { placement: Some(1) }]` (unless in catchup mode)

#### Scenario: TagChange NextOpponentPlayerId
- **WHEN** controller receives `LogEvent::TagChange` with `GameTag::NextOpponentPlayerId` and value > 0
- **THEN** controller stores the next opponent ID for combat screenshot capture

### Requirement: Player management

The controller SHALL create and update `BgPlayer` entries when receiving player-related events.

#### Scenario: Player event creates player
- **WHEN** controller receives `LogEvent::Player` with entity_id, player_id, name, and account IDs
- **THEN** controller creates or merges `BgPlayer`, marks as local if account IDs are non-zero, and returns `[StateChange::LocalPlayerIdentified]` if local

#### Scenario: FullEntity with BG hero links to player
- **WHEN** controller receives `LogEvent::FullEntity` with BG hero card_id, controller tag, and zone=1 (PLAY)
- **THEN** controller links the hero entity to the corresponding player by player_number

#### Scenario: PlayerLeaderboardPlace creates opponent entry
- **WHEN** controller receives `LogEvent::TagChange` with `GameTag::PlayerLeaderboardPlace` for an entity with no existing player
- **THEN** controller creates a placeholder `BgPlayer` with hero_entity_id set and returns `StateChange::OpponentListUpdated` when enough opponents exist

### Requirement: Hero choice handling

The controller SHALL forward hero choice events and hero selection events.

#### Scenario: HeroChoicesAvailable event
- **WHEN** controller receives `LogEvent::HeroChoicesAvailable { choices }`
- **THEN** controller returns `[StateChange::HeroChoicesAvailable { choices }]`

#### Scenario: HeroSelected during hero selection phase
- **WHEN** controller receives `LogEvent::HeroSelected { entity_id, card_id }` and phase is `HeroSelection`
- **THEN** controller links hero to local player and returns `[StateChange::HeroSelected { entity_id, card_id }]`

#### Scenario: HeroSelected outside hero selection phase
- **WHEN** controller receives `LogEvent::HeroSelected { entity_id, card_id }` and phase is not `HeroSelection`
- **THEN** controller ignores the event and returns empty `Vec`

### Requirement: Catchup mode behavior

The controller SHALL suppress certain state changes during catchup mode to avoid UI side effects for historical events.

#### Scenario: GameStarted suppressed during catchup
- **WHEN** controller is in catchup mode and receives `LogEvent::CreateGame`
- **THEN** controller resets state but does NOT return `StateChange::GameStarted`

#### Scenario: CombatStarted suppressed during catchup
- **WHEN** controller is in catchup mode and phase transitions to `Combat`
- **THEN** controller does NOT return `StateChange::CombatStarted` (no screenshot capture)

#### Scenario: GameEnded suppressed during catchup
- **WHEN** controller is in catchup mode and leaderboard position indicates elimination/win
- **THEN** controller does NOT return `StateChange::GameEnded` (historical data)

### Requirement: GameOver recovery

The controller SHALL recover from false positive game end detection when game activity continues.

#### Scenario: BoardVisualState=1 during GameOver
- **WHEN** controller receives `LogEvent::TagChange` with `GameTag::BoardVisualState` value 1 and phase is `GameOver`
- **THEN** controller sets phase to `Recruit` and returns `[StateChange::GameStarted, StateChange::RecruitStarted]` (unless in catchup mode)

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

### Requirement: Hero name resolution callback

The controller SHALL accept an optional callback for resolving hero card IDs to display names, used when creating placeholder opponent entries.

#### Scenario: Hero name resolution for opponent
- **WHEN** controller creates a placeholder player from `PlayerLeaderboardPlace` event
- **THEN** controller calls `hero_name_resolver(card_id)` if provided, otherwise uses card_id or "Player N" as name
