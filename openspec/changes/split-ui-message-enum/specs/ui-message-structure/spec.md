## ADDED Requirements

### Requirement: Hierarchical message enum structure

The UI messaging system SHALL organize messages into a top-level `UiCommand` enum containing domain-specific nested enums. The nested enums SHALL be:
- `GameCommand` - game lifecycle and phase events
- `HeroPickingCommand` - hero selection phase events  
- `WindowCommand` - Hearthstone process and window events
- `OpponentCommand` - opponent tracking and screenshot events
- `SessionCommand` - session recording events

#### Scenario: Message construction uses nested enum
- **WHEN** code constructs a turn changed message
- **THEN** it uses `UiCommand::Game(GameCommand::TurnChanged(turn))`

#### Scenario: Message matching uses nested pattern
- **WHEN** the GTK handler receives a message
- **THEN** it matches on the outer variant first, then the inner variant

### Requirement: GameCommand enum variants

The `GameCommand` enum SHALL contain the following variants:
- `TurnChanged(u32)` - turn number changed
- `Started { game_id: String }` - new game started
- `Ended` - game ended
- `HeroSelectionStarted` - hero picking phase began
- `CombatStarted` - combat phase began
- `RecruitStarted` - recruit phase began
- `CatchupComplete { turn: u32, is_game_active: bool, game_id: Option<String> }` - mid-game catchup finished

#### Scenario: Game started message contains game_id
- **WHEN** a new game starts
- **THEN** `GameCommand::Started` includes the `game_id` derived from log timestamp

#### Scenario: Phase change messages have no payload
- **WHEN** game phase changes to hero selection, combat, or recruit
- **THEN** the corresponding variant (`HeroSelectionStarted`, `CombatStarted`, `RecruitStarted`) carries no data

### Requirement: HeroPickingCommand enum variants

The `HeroPickingCommand` enum SHALL contain the following variants:
- `ChoicesAvailable { choices: Vec<HeroChoice> }` - hero choices detected
- `StatsLoaded { stats: Vec<(i32, HeroStatsDisplay)> }` - stats fetched from API
- `GuidesLoaded { guides: Vec<(i32, String)> }` - guides fetched from API
- `DbfIdsResolved { card_id_to_dbf_id: Vec<(String, i32)> }` - card IDs resolved to DBF IDs
- `StatsError { message: String }` - API request failed
- `Selected { entity_id: u32, card_id: String }` - hero was selected

#### Scenario: Stats loaded message contains DBF ID mapping
- **WHEN** hero stats are loaded from the API
- **THEN** `HeroPickingCommand::StatsLoaded` contains stats keyed by DBF ID

#### Scenario: Hero selected includes both entity and card ID
- **WHEN** player selects a hero
- **THEN** `HeroPickingCommand::Selected` includes both `entity_id` and `card_id`

### Requirement: WindowCommand enum variants

The `WindowCommand` enum SHALL contain the following variants:
- `HearthstoneRunning` - Hearthstone process detected
- `HearthstoneStopped` - Hearthstone process exited
- `GeometryChanged(WindowGeometry)` - window position/size changed
- `GeometryLost` - window closed (process may still run)

#### Scenario: Geometry changed carries window dimensions
- **WHEN** Hearthstone window moves or resizes
- **THEN** `WindowCommand::GeometryChanged` includes the `WindowGeometry` struct

#### Scenario: Geometry lost is distinct from process stopped
- **WHEN** Hearthstone window closes but process continues
- **THEN** `WindowCommand::GeometryLost` is sent (not `HearthstoneStopped`)

### Requirement: OpponentCommand enum variants

The `OpponentCommand` enum SHALL contain the following variants:
- `ListUpdated { player_numbers: Vec<i32>, player_names: HashMap<i32, String> }` - leaderboard order changed
- `HoverEnter { player_id: i32, cursor_x: i32, cursor_y: i32 }` - cursor entered opponent portrait
- `HoverLeave` - cursor left opponent portraits
- `CaptureBoard { player_id: i32, turn: u32 }` - request screenshot capture

#### Scenario: List updated includes player names
- **WHEN** leaderboard updates
- **THEN** `OpponentCommand::ListUpdated` includes both `player_numbers` and `player_names`

#### Scenario: Hover enter includes cursor position
- **WHEN** cursor enters an opponent portrait
- **THEN** `OpponentCommand::HoverEnter` includes screen coordinates for popup positioning

### Requirement: SessionCommand enum variants

The `SessionCommand` enum SHALL contain the following variants:
- `GameRecorded { placement: i32, hero_card_id: Option<String>, duration_secs: Option<u64> }` - game result saved

#### Scenario: Game recorded includes all metadata
- **WHEN** a game result is recorded to the database
- **THEN** `SessionCommand::GameRecorded` includes placement, hero, and duration

### Requirement: Backward compatible type alias

The system SHALL provide `pub type UiMessage = UiCommand` during migration to allow incremental updates of call sites.

#### Scenario: Existing code using UiMessage compiles
- **WHEN** code references `UiMessage`
- **THEN** it resolves to `UiCommand` via the type alias

### Requirement: UiSender helper methods

The `UiSender` helper methods SHALL construct the appropriate nested enum internally, so callers using helpers require no changes.

#### Scenario: send_turn_changed constructs nested enum
- **WHEN** code calls `ui_sender.send_turn_changed(5)`
- **THEN** it sends `UiCommand::Game(GameCommand::TurnChanged(5))`

#### Scenario: send_game_started constructs nested enum
- **WHEN** code calls `ui_sender.send_game_started(game_id)`
- **THEN** it sends `UiCommand::Game(GameCommand::Started { game_id })`
