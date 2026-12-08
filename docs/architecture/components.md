# Component Breakdown

This document provides detailed specifications for each component in the Battlegrounds Tracker architecture.

## Core Layer Components

### 1. Log Parser (`core/log_parser/`)

**Purpose:** Parse Hearthstone's Power.log file into structured events.

**Subcomponents:**

| File | Responsibility |
|------|----------------|
| `parser.rs` | Main parsing logic, line routing |
| `patterns.rs` | Compiled regex patterns |
| `handlers.rs` | Specific line type handlers |

**Key Types:**

```rust
/// Raw log line with metadata
pub struct LogLine {
    pub timestamp: DateTime<Local>,
    pub logger: LoggerType,      // GameState, PowerTaskList, PowerProcessor
    pub content: String,
}

/// Log event types that can be parsed
pub enum LogEvent {
    CreateGame,
    CreatePlayer { id: i32, name: String, is_local: bool },
    CreateEntity { id: i32, card_id: String, tags: Vec<(GameTag, i32)> },
    TagChange { entity_id: i32, tag: GameTag, value: i32 },
    BlockStart { block_type: BlockType, entity_id: i32 },
    BlockEnd,
    ShowEntity { entity_id: i32, card_id: String },
    FullEntity { entity_id: i32, card_id: String, tags: Vec<(GameTag, i32)> },
    HideEntity { entity_id: i32 },
    MetaData { meta_type: MetaDataType, data: i32 },
}

/// Logger types in Power.log
pub enum LoggerType {
    GameState,
    PowerTaskList,
    PowerProcessor,
}
```

**Key Regex Patterns:**

```rust
lazy_static! {
    // Timestamp: D 12:34:56.7890123
    static ref TIMESTAMP: Regex = Regex::new(
        r"^D (\d{2}:\d{2}:\d{2}\.\d+)"
    ).unwrap();
    
    // CREATE_GAME
    static ref CREATE_GAME: Regex = Regex::new(
        r"CREATE_GAME"
    ).unwrap();
    
    // TAG_CHANGE Entity=[name=...] tag=TAG value=VALUE
    static ref TAG_CHANGE: Regex = Regex::new(
        r"TAG_CHANGE Entity=\[.*?id=(\d+).*?\] tag=(\w+) value=(\d+)"
    ).unwrap();
    
    // FULL_ENTITY - Creating ID=123 CardID=CARD_ID
    static ref FULL_ENTITY: Regex = Regex::new(
        r"FULL_ENTITY - Creating ID=(\d+) CardID=(\S*)"
    ).unwrap();
    
    // tag=TAG value=VALUE (inside entity blocks)
    static ref TAG_VALUE: Regex = Regex::new(
        r"tag=(\w+) value=(-?\d+)"
    ).unwrap();
}
```

**Public API:**

```rust
pub struct LogParser {
    // Internal state for multi-line parsing
    current_block: Option<BlockContext>,
    pending_entity: Option<PendingEntity>,
}

impl LogParser {
    pub fn new() -> Self;
    
    /// Parse a single line, may return multiple events
    pub fn parse_line(&mut self, line: &str) -> Vec<LogEvent>;
    
    /// Reset parser state (e.g., on new game)
    pub fn reset(&mut self);
}
```

---

### 2. Entity System (`core/entities/`)

**Purpose:** Represent game entities with their tags and relationships.

**Key Types:**

```rust
/// A game entity (player, minion, spell, etc.)
#[derive(Debug, Clone)]
pub struct Entity {
    pub id: EntityId,
    pub card_id: Option<CardId>,
    tags: HashMap<GameTag, i32>,
}

/// Strongly-typed entity ID
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EntityId(pub i32);

/// Strongly-typed card ID
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CardId(pub String);

/// Player entity with BG-specific data
#[derive(Debug)]
pub struct Player {
    pub entity_id: EntityId,
    pub name: String,
    pub is_local: bool,
    pub hero_card_id: Option<CardId>,
    pub hero_power_entity: Option<EntityId>,
    pub board: Vec<EntityId>,       // Minions on board
    pub hand: Vec<EntityId>,        // Cards in hand (for local player)
    pub health: i32,
    pub armor: i32,
    pub tavern_tier: i32,
    pub gold: i32,
    pub placement: Option<i32>,     // Final placement (1-8)
}
```

**Game Tags (subset for BG):**

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum GameTag {
    // Core tags
    Zone = 49,
    ZonePosition = 50,
    Controller = 51,
    CardType = 202,
    
    // Combat stats
    Health = 45,
    Atk = 47,
    
    // BG-specific
    PlayerTechLevel = 2029,    // Tavern tier
    PlayerLeaderboardPlace = 2056,
    NumTurnsInPlay = 1256,
    
    // State
    Exhausted = 393,
    Frozen = 260,
    Taunt = 190,
    DivineShield = 194,
    Poisonous = 363,
    Reborn = 2129,
    Windfury = 189,
    
    // BG combat
    BaconHeroCanTriggerHeroPower = 2451,
    BaconTripleBuffed = 2427,
    
    // Unknown - passthrough
    Unknown(i32),
}
```

**Entity Manager:**

```rust
/// Manages all entities in current game
pub struct EntityManager {
    entities: HashMap<EntityId, Entity>,
    players: [Option<Player>; 8],  // BG has up to 8 players
    local_player_id: Option<EntityId>,
    game_entity_id: Option<EntityId>,
}

impl EntityManager {
    pub fn new() -> Self;
    
    /// Create or update entity
    pub fn create_entity(&mut self, id: EntityId, card_id: Option<CardId>);
    pub fn set_tag(&mut self, id: EntityId, tag: GameTag, value: i32);
    
    /// Query entities
    pub fn get_entity(&self, id: EntityId) -> Option<&Entity>;
    pub fn get_player(&self, id: EntityId) -> Option<&Player>;
    pub fn get_local_player(&self) -> Option<&Player>;
    
    /// Zone queries
    pub fn get_entities_in_zone(&self, zone: Zone) -> Vec<&Entity>;
    pub fn get_player_board(&self, player_id: EntityId) -> Vec<&Entity>;
    
    /// Clear all (new game)
    pub fn clear(&mut self);
}
```

---

### 3. Game State (`core/game/`)

**Purpose:** Track high-level game state and phase transitions.

**Key Types:**

```rust
/// Current game phase
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamePhase {
    Invalid,
    Loading,
    Playing,
    GameOver,
}

/// Battlegrounds-specific phase
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BgPhase {
    NotInGame,
    HeroSelection,
    Recruit,
    Combat,
    GameOver,
}

/// Complete game state
#[derive(Debug)]
pub struct GameState {
    pub game_phase: GamePhase,
    pub bg_phase: BgPhase,
    pub turn: u32,
    pub is_battlegrounds: bool,
    pub entities: EntityManager,
    pub combat_info: Option<CombatInfo>,
}

/// Combat state for Bob's Buddy
#[derive(Debug, Clone)]
pub struct CombatInfo {
    pub turn: u32,
    pub player_board: BoardState,
    pub opponent_board: BoardState,
    pub player_hero: HeroInfo,
    pub opponent_hero: HeroInfo,
}

#[derive(Debug, Clone)]
pub struct BoardState {
    pub minions: Vec<MinionState>,
    pub secrets: Vec<SecretInfo>,      // If any BG secrets exist
}

#[derive(Debug, Clone)]
pub struct MinionState {
    pub card_id: CardId,
    pub attack: i32,
    pub health: i32,
    pub taunt: bool,
    pub divine_shield: bool,
    pub poisonous: bool,
    pub reborn: bool,
    pub windfury: bool,
    pub venomous: bool,      // Same as poisonous for BG
    pub golden: bool,
}
```

**State Manager:**

```rust
pub struct GameStateManager {
    state: RwLock<GameState>,
    event_tx: broadcast::Sender<GameEvent>,
}

impl GameStateManager {
    pub fn new(event_tx: broadcast::Sender<GameEvent>) -> Self;
    
    /// Process log event and update state
    pub async fn process_event(&self, event: LogEvent);
    
    /// Query current state
    pub fn current_state(&self) -> RwLockReadGuard<GameState>;
    pub fn is_in_game(&self) -> bool;
    pub fn current_phase(&self) -> BgPhase;
    
    /// Reset for new game
    pub fn reset(&self);
}
```

---

### 4. Combat Simulator (`core/simulation/`)

**Purpose:** Simulate BG combat outcomes (Bob's Buddy functionality).

**Key Types:**

```rust
/// Simulation result
#[derive(Debug, Clone)]
pub struct SimulationResult {
    pub win_rate: f64,           // 0.0 - 1.0
    pub tie_rate: f64,
    pub loss_rate: f64,
    pub average_damage_dealt: f64,
    pub average_damage_taken: f64,
    pub lethal_chance: f64,      // Chance opponent kills player
    pub death_chance: f64,       // Chance player dies
    pub iterations: u32,
    pub duration_ms: u64,
}

/// Minion in simulation
#[derive(Debug, Clone)]
pub struct SimMinion {
    pub card_id: CardId,
    pub base_attack: i32,
    pub base_health: i32,
    pub current_attack: i32,
    pub current_health: i32,
    
    // Keywords
    pub taunt: bool,
    pub divine_shield: bool,
    pub poisonous: bool,
    pub reborn: bool,
    pub windfury: i32,          // 1 = windfury, 2 = mega-windfury
    pub deathrattle: Vec<DeathrattleEffect>,
    pub start_of_combat: Vec<StartOfCombatEffect>,
    pub on_attack: Vec<OnAttackEffect>,
    pub on_damage: Vec<OnDamageEffect>,
    pub aura: Option<AuraEffect>,
    
    // State
    pub attacks_remaining: i32,
    pub golden: bool,
    pub enchantments: Vec<Enchantment>,
}

/// Combat state during simulation
pub struct SimulationState {
    pub player_board: Vec<SimMinion>,
    pub opponent_board: Vec<SimMinion>,
    pub player_hero: SimHero,
    pub opponent_hero: SimHero,
    pub rng: SmallRng,
    pub attack_index: usize,
    pub attacker_is_player: bool,
}
```

**Simulator API:**

```rust
pub struct CombatSimulator {
    card_database: Arc<CardDatabase>,
    thread_pool: ThreadPool,
}

impl CombatSimulator {
    pub fn new(card_database: Arc<CardDatabase>) -> Self;
    
    /// Run simulation with given number of iterations
    pub async fn simulate(
        &self,
        combat_info: &CombatInfo,
        iterations: u32,
    ) -> SimulationResult;
    
    /// Cancel ongoing simulation
    pub fn cancel(&self);
    
    /// Check if simulation is running
    pub fn is_running(&self) -> bool;
}
```

---

## Service Layer Components

### 5. Log Watcher Service (`services/log_watcher.rs`)

**Purpose:** Watch Power.log for changes and stream new lines.

```rust
pub struct LogWatcherService {
    log_path: PathBuf,
    watcher: RecommendedWatcher,
    file_position: u64,
    event_tx: mpsc::Sender<String>,
}

impl LogWatcherService {
    pub async fn new(log_path: PathBuf) -> Result<Self>;
    
    /// Start watching (spawns background task)
    pub async fn start(&mut self) -> mpsc::Receiver<String>;
    
    /// Stop watching
    pub async fn stop(&mut self);
    
    /// Check if log file exists
    pub fn log_exists(&self) -> bool;
}
```

**Implementation Notes:**
- Uses `notify` crate for cross-platform file watching
- On Linux: inotify backend
- Handles log rotation (file truncation/replacement)
- Debounces rapid changes

---

### 6. API Client (`services/api/`)

**Purpose:** Communicate with HSReplay/Tier7 APIs.

**HSReplay Client:**

```rust
pub struct HsReplayClient {
    http: reqwest::Client,
    base_url: String,
    api_key: String,
    token: Option<OAuthToken>,
}

impl HsReplayClient {
    pub fn new(api_key: String) -> Self;
    
    /// OAuth login flow
    pub async fn start_oauth(&self) -> Result<OAuthUrl>;
    pub async fn complete_oauth(&mut self, code: &str) -> Result<()>;
    
    /// Upload replay
    pub async fn upload_replay(&self, replay: &ReplayData) -> Result<UploadResult>;
    
    /// Get user info
    pub async fn get_user(&self) -> Result<UserInfo>;
}
```

**Tier7 Client:**

```rust
pub struct Tier7Client {
    http: reqwest::Client,
    base_url: String,
    hsreplay_client: Arc<HsReplayClient>,
}

impl Tier7Client {
    pub fn new(hsreplay_client: Arc<HsReplayClient>) -> Self;
    
    /// Hero picking stats
    pub async fn get_hero_stats(
        &self,
        mmr_range: MmrRange,
        available_races: &[Race],
    ) -> Result<Vec<HeroStats>>;
    
    /// Quest picking stats
    pub async fn get_quest_stats(
        &self,
        hero_card_id: &str,
        turn: u32,
    ) -> Result<Vec<QuestStats>>;
    
    /// Trinket picking stats
    pub async fn get_trinket_stats(
        &self,
        hero_card_id: &str,
        slot: TrinketSlot,
    ) -> Result<Vec<TrinketStats>>;
    
    /// Composition guide
    pub async fn get_comp_stats(
        &self,
        mmr_range: MmrRange,
    ) -> Result<CompositionGuide>;
}
```

**Response Types:**

```rust
#[derive(Debug, Clone, Deserialize)]
pub struct HeroStats {
    pub card_id: String,
    pub name: String,
    pub tier: i32,                   // S/A/B/C/D -> 1-5
    pub avg_placement: f64,
    pub pick_rate: f64,
    pub top4_rate: f64,
    pub win_rate: f64,               // 1st place rate
    pub games_played: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuestStats {
    pub quest_card_id: String,
    pub reward_card_id: String,
    pub tier: i32,
    pub avg_completion_turn: f64,
    pub avg_placement: f64,
    pub pick_rate: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TrinketStats {
    pub card_id: String,
    pub name: String,
    pub tier: i32,
    pub avg_placement: f64,
    pub pick_rate: f64,
}
```

---

### 7. Card Database Service (`services/card_database.rs`)

**Purpose:** Load and query card definitions.

```rust
pub struct CardDatabase {
    cards: HashMap<CardId, Card>,
    minions_by_tier: [Vec<CardId>; 6],  // Tavern tiers 1-6
    heroes: Vec<CardId>,
    hero_powers: HashMap<CardId, CardId>,  // Hero -> Hero Power
}

#[derive(Debug, Clone)]
pub struct Card {
    pub id: CardId,
    pub dbf_id: i32,
    pub name: String,
    pub card_type: CardType,
    pub cost: i32,
    pub attack: Option<i32>,
    pub health: Option<i32>,
    pub text: Option<String>,
    pub race: Option<Race>,
    pub mechanics: Vec<String>,
    pub battlegrounds_tier: Option<i32>,
    pub battlegrounds_hero: bool,
}

impl CardDatabase {
    /// Load from HearthSim JSON
    pub async fn load(path: &Path) -> Result<Self>;
    
    /// Download latest from HearthSim
    pub async fn update() -> Result<()>;
    
    /// Query
    pub fn get_card(&self, id: &CardId) -> Option<&Card>;
    pub fn get_minions_for_tier(&self, tier: i32) -> &[CardId];
    pub fn get_all_heroes(&self) -> &[CardId];
    pub fn get_hero_power(&self, hero_id: &CardId) -> Option<&CardId>;
}
```

---

### 7a. Simulator Sidecar Client (`services/simulator.rs`) — SHIPPED

**Purpose:** Own the long-lived Node sidecar that runs Firestone's open-source
BG combat simulator (`@firestone-hs/simulate-bgs-battle`, version pinned in
`sidecar/package.json`), and expose a minimal typed surface for odds
requests.

```rust
pub struct SimulatorService {
    config: SimulatorConfig,          // node path, sidecar dir, workers, timeouts
    process: Option<SidecarProcess>,  // child + stdin/stdout pipes
    next_id: u64,                     // request ids (== odds generation)
}

impl SimulatorService {
    pub async fn ensure_running(&mut self) -> Result<(), SimError>;  // lazy spawn
    pub async fn ping(&mut self) -> Result<(), SimError>;            // liveness probe
    pub async fn simulate(&mut self, input: Value, sims: u32)
        -> Result<SimOutcome, SimError>;
    pub async fn shutdown(&mut self) -> Result<(), SimError>;
}
```

**Protocol (JSON-lines over stdio):**
- Requests: `{"id": N, "op": "ping"|"simulate", "input": BgsBattleInfo,
  "sims": K, "maxDurationMs": M}`
- One `ready` line on startup (`{"ready":true,...,"cardsSource":...}`),
  then `partial` progress lines, then a final `{"id": N, "result": ...}`
  or `{"id": N, "error": "..."}` per request.
- Responses for stale/foreign ids are ignored (mid-combat rerun
  stale-guard); the sidecar processes one job at a time.

**Key behaviors:**
- Persistent + lazily started (cold start parses the card DB, ≤60 s ready
  budget); killed on drop; one respawn per failed request attempt.
- Per-request budget: 5 s readline timeout; library
  `maxAcceptableDuration` = 4 s (self-truncating partial counts instead of
  client abandonment).
- Node resolution: `BG_SIM_NODE_PATH` → `PATH` search. Nodes errors are
  typed (`SimError::NodeNotFound` etc.); setup failures (no node) produce a
  visible panel message, transient failures hide the panel silently.
- Sidecar dir resolution: `BG_SIM_SIDECAR_DIR` → `$APPDIR/usr/...
  /sidecar/` → repo `sidecar/` (dev).

---

### 7b. Log→Sim Mapper (`services/sim_mapper.rs`) — SHIPPED

**Purpose:** Convert current `GameState` entities into the `BgsBattleInfo`
JSON the simulator expects, with cardId validation against the card DB.

- Maps both boards: minion entities (cardId, atk/health incl. attached
  enchantment stat merge, keywords, trinkets + `globalInfo` counters);
  hero/player context; excludes dead minions (mapped health ≤ 0) — required
  for mid-combat rerun rebuilds.
- Deliberate exclusions: hero powers, quests/anomalies, `validTribes`.
- Unknown cardIds are rejected (no silent garbage into the simulator).
- The same built input feeds both the simulator dispatch and the
  opponent-board popup tiles.

---

### 7c. Opponent Boards Service (`services/opponent_board/`) — SHIPPED

**Purpose:** Capture and persist per-player opponent board snapshots from
the log stream (replaces the removed screenshot pipeline; no memory
reading).

- **Memory** (`mod.rs` `OpponentBoards`): in-memory snapshots keyed by
  player number, write-through to SQLite.
- **Store** (`store.rs` `OpponentBoardStore`): SQLite table
  `opponent_boards` keyed by game id, at `<data dir>/tracker.db`; write
  failures degrade to in-memory only.
- **Snapshots** (`snapshot.rs`): per-minion card id + stats, serialized as
  JSON (tiles rendered by the popup).
- **Catchup capture:** when tracking starts mid-game, snapshots for missed
  combats are deferred and retried, with a final pass to fill gaps; inputs
  are gated by the same dispatch-readiness checks as the simulator.

---

### 7d. Card Art Service (`services/card_art.rs`) — SHIPPED

**Purpose:** Fetch and cache minion card art for the opponent board popup.

- Downloads from HearthstoneJSON:
  `https://art.hearthstonejson.com/v1/256x/{cardId}.jpg`
- Caches under `~/.cache/battlegrounds-tracker/art/` (XDG-respected);
  subsequent shows are offline.
- Popup renders crops as 64px circular card tiles (7 per row) with stat
  gems and keyword pips.

---

## ViewModel Layer Components

### 8. Hero Picking ViewModel (`viewmodels/hero_picking.rs`)

**Purpose:** Manage UI state for hero selection overlay.

```rust
pub struct HeroPickingViewModel {
    // Observable state
    heroes: RefCell<Vec<HeroDisplayData>>,
    is_visible: Cell<bool>,
    is_loading: Cell<bool>,
    error_message: RefCell<Option<String>>,
    
    // Dependencies
    tier7_client: Arc<Tier7Client>,
    event_rx: broadcast::Receiver<GameEvent>,
    
    // Notify callbacks
    observers: RefCell<Vec<Box<dyn Fn(&str)>>>,
}

#[derive(Debug, Clone)]
pub struct HeroDisplayData {
    pub card_id: String,
    pub name: String,
    pub tier_label: String,         // "S", "A", "B", etc.
    pub tier_color: Color,
    pub avg_placement: String,      // "4.2"
    pub pick_rate: String,          // "12.3%"
    pub top4_rate: String,          // "56.7%"
}

impl HeroPickingViewModel {
    pub fn new(tier7_client: Arc<Tier7Client>) -> Self;
    
    /// Connect to game events
    pub async fn start(&mut self, event_rx: broadcast::Receiver<GameEvent>);
    
    /// Observable getters
    pub fn heroes(&self) -> Ref<Vec<HeroDisplayData>>;
    pub fn is_visible(&self) -> bool;
    pub fn is_loading(&self) -> bool;
    pub fn error_message(&self) -> Option<String>;
    
    /// Property change notification
    pub fn connect_notify<F: Fn(&str) + 'static>(&self, f: F);
}
```

---

### 9. Composition ViewModel (`viewmodels/composition.rs`)

**Purpose:** Manage composition guides display state.

```rust
pub struct CompositionViewModel {
    // State
    guides: RefCell<Vec<CompositionGuide>>,
    is_visible: Cell<bool>,
    is_minimized: Cell<bool>,
    selected_composition: Cell<Option<usize>>,
}

impl CompositionViewModel {
    pub fn new() -> Self;
    
    /// Set guides from API response
    pub fn set_guides(&self, guides: Vec<CompositionGuide>);
    
    /// Visibility control
    pub fn set_visible(&self, visible: bool);
    pub fn is_visible(&self) -> bool;
    
    /// Minimize/restore
    pub fn set_minimized(&self, minimized: bool);
    pub fn is_minimized(&self) -> bool;
    
    /// Get current guides
    pub fn guides(&self) -> Ref<Vec<CompositionGuide>>;
}
```

---

### 10. Bob's Buddy ViewModel (`ui/odds_viewmodel.rs`) — SHIPPED as OddsViewModel

**Purpose:** State for the combat odds panel: W/T/L result display, phases
(None/Recruit/Combat), display states (Idle/Pending/Result/SetupError/
Hidden), minimize/restore, and the global overlay gate
("Hearthstone running AND BG game active").

- Live result during combat, last result (dimmed/stale) during shop;
  transient failures hide the panel silently; setup failures (Node.js
  missing) show a visible message.
- Mid-combat rerun results update the numbers in place (no hide/flicker);
  only the newest dispatch generation may deliver a result.
- `state_hash()` enables 250 ms poll-based change detection in the panel.

Rendered by `src/ui/panels/odds_panel.rs` (bottom-right: percentages +
proportional color bar, dimmed during shop, `>99%`/`<1%` honesty rule).

### 10b. Opponent Board Popup (`ui/panels/opponent_board_popup.rs`) — SHIPPED

**Purpose:** Popup grid of the opponent's last-seen board: 64px circular
card-art tiles (7 per row) with stat gems, keyword pips, staleness label
("Turn N (last seen)"). Reads from `OpponentBoards` + `CardArtService`.
Themed background, content-driven width; dead opponents show the original
hero with a "Ghost (eliminated)" badge.

---

### 11. Overlay Window (`ui/overlay/`)

**Purpose:** GTK4 overlay window using gtk4-layer-shell.

```rust
pub struct OverlayWindow {
    window: gtk4::ApplicationWindow,
    layer_shell: gtk4_layer_shell::LayerShell,
    panels: OverlayPanels,
}

pub struct OverlayPanels {
    pub hero_picking: HeroPickingPanel,
    pub composition_guides: CompositionGuidesPanel,
    pub opponent_list: OpponentListPanel,
    pub turn_counter: TurnCounterPanel,
    pub control_bar: ControlBarPanel,
}

impl OverlayWindow {
    pub fn new(app: &gtk4::Application) -> Self;
    
    /// Configure layer shell
    fn setup_layer_shell(&self);
    
    /// Show/hide panels
    pub fn show_panel(&self, panel: PanelType);
    pub fn hide_panel(&self, panel: PanelType);
    pub fn hide_all(&self);
    
    /// Position overlay relative to game window
    pub fn update_position(&self, game_rect: Rectangle);
    
    /// Set click-through mode
    pub fn set_click_through(&self, enabled: bool);
}
```

**Layer Shell Setup:**

```rust
fn setup_layer_shell(&self) {
    gtk4_layer_shell::init_for_window(&self.window);
    gtk4_layer_shell::set_layer(&self.window, Layer::Overlay);
    gtk4_layer_shell::set_anchor(&self.window, Edge::Top, true);
    gtk4_layer_shell::set_anchor(&self.window, Edge::Left, true);
    gtk4_layer_shell::set_keyboard_mode(&self.window, KeyboardMode::None);
    
    // Make click-through by default
    // Note: This requires compositor support
}
```

---

### 12. Individual Panels (`ui/overlay/panels/`)

**Hero Picking Panel:**

```rust
pub struct HeroPickingPanel {
    container: gtk4::Box,
    hero_rows: Vec<HeroRow>,
    viewmodel: Arc<HeroPickingViewModel>,
}

impl HeroPickingPanel {
    pub fn new(viewmodel: Arc<HeroPickingViewModel>) -> Self;
    
    /// Bind to viewmodel
    fn bind_viewmodel(&self);
    
    /// Update display
    fn update_heroes(&self, heroes: &[HeroDisplayData]);
}
```

**Composition Guides Panel:**

```rust
pub struct CompositionGuidesPanel {
    container: gtk4::Box,
    guide_rows: Vec<GuideRow>,
    viewmodel: Arc<CompositionViewModel>,
}
```

**Opponent List Panel:**

```rust
pub struct OpponentListPanel {
    container: gtk4::Box,
    opponent_rows: Vec<OpponentRow>,
    screenshot_popup: ScreenshotPopup,
}
```

**Bob's Buddy Panel (Future):**

```rust
pub struct BobsBuddyPanel {
    container: gtk4::Box,
    win_bar: gtk4::ProgressBar,
    tie_bar: gtk4::ProgressBar,
    loss_bar: gtk4::ProgressBar,
    win_label: gtk4::Label,
    tie_label: gtk4::Label,
    loss_label: gtk4::Label,
    lethal_warning: gtk4::Label,
    viewmodel: Arc<BobsBuddyViewModel>,
}
```

---

## Data Layer Components

### 13. Configuration (`data/config.rs`)

**Purpose:** JSON-based configuration persistence.

```rust
pub struct Config {
    pub show_composition_guides: bool,
    pub show_opponent_list: bool,
    // ... other settings
}

impl Config {
    /// Load from XDG config directory
    pub fn load() -> Result<Self>;
    
    /// Save to XDG config directory
    pub fn save(&self) -> Result<()>;
    
    /// Get default config
    pub fn default() -> Self;
}
```

**Location:** `~/.config/battlegrounds-tracker/config.json`

---

## Utility Components

### 14. Coordinate System (`utils/coordinates.rs`)

**Purpose:** Convert between game coordinates and screen coordinates.

```rust
/// Game coordinate rectangle
#[derive(Debug, Clone, Copy)]
pub struct GameRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Overlay positioning
pub struct OverlayPosition {
    pub hero_picking: Rectangle,
    pub session: Rectangle,
    pub bobs_buddy: Rectangle,
    pub turn_counter: Rectangle,
}

impl OverlayPosition {
    /// Calculate panel positions based on game window
    pub fn from_game_rect(game: GameRect, config: &OverlayConfig) -> Self;
}

/// Hearthstone uses a virtual 1600x1200 coordinate system
pub fn game_to_screen(
    game_coord: Point,
    game_rect: GameRect,
) -> Point {
    let scale_x = game_rect.width as f64 / 1600.0;
    let scale_y = game_rect.height as f64 / 1200.0;
    
    Point {
        x: game_rect.x + (game_coord.x as f64 * scale_x) as i32,
        y: game_rect.y + (game_coord.y as f64 * scale_y) as i32,
    }
}
```

---

### 15. Platform Detection (`utils/platform.rs`)

**Purpose:** Detect display server and Hearthstone paths.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayServer {
    Wayland,
    X11,
    Unknown,
}

pub fn detect_display_server() -> DisplayServer {
    if std::env::var("WAYLAND_DISPLAY").is_ok() {
        DisplayServer::Wayland
    } else if std::env::var("DISPLAY").is_ok() {
        DisplayServer::X11
    } else {
        DisplayServer::Unknown
    }
}

/// Find Hearthstone log directory
pub fn find_hearthstone_log_path() -> Option<PathBuf> {
    // Common locations for Wine/Proton Hearthstone
    let candidates = [
        // Steam Proton
        dirs::home_dir()?.join(".steam/steam/steamapps/compatdata/1106..."),
        // Lutris Wine
        dirs::home_dir()?.join("Games/battlenet/..."),
        // Custom
        dirs::config_dir()?.join("battlegrounds-tracker/hearthstone_path"),
    ];
    
    candidates.into_iter().find(|p| p.exists())
}

/// Find Power.log specifically
pub fn find_power_log() -> Option<PathBuf> {
    let hs_path = find_hearthstone_log_path()?;
    let log_path = hs_path.join("Logs/Power.log");
    log_path.exists().then_some(log_path)
}
```

---

## Component Dependencies

```
┌─────────────────────────────────────────────────────────────────────┐
│                         Dependency Graph                             │
├─────────────────────────────────────────────────────────────────────┤
│                                                                      │
│  ┌───────────┐                                                       │
│  │   main    │                                                       │
│  └─────┬─────┘                                                       │
│        │                                                             │
│        ▼                                                             │
│  ┌───────────┐     ┌───────────────┐     ┌──────────────────┐       │
│  │Application├────►│OverlayWindow  ├────►│     Panels       │       │
│  └─────┬─────┘     └───────────────┘     └────────┬─────────┘       │
│        │                                          │                  │
│        │                                          ▼                  │
│        │                                 ┌──────────────────┐        │
│        │                                 │   ViewModels     │        │
│        │                                 └────────┬─────────┘        │
│        │                                          │                  │
│        ▼                                          ▼                  │
│  ┌───────────┐     ┌───────────────┐     ┌──────────────────┐       │
│  │ Controller├────►│  GameState    │◄───┤  API Clients     │       │
│  └─────┬─────┘     └───────┬───────┘     └──────────────────┘       │
│        │                   │                                         │
│        │                   ▼                                         │
│        │           ┌───────────────┐                                 │
│        │           │ EntityManager │                                 │
│        │           └───────┬───────┘                                 │
│        │                   │                                         │
│        ▼                   ▼                                         │
│  ┌───────────┐     ┌───────────────┐     ┌──────────────────┐       │
│  │LogWatcher ├────►│  LogParser    │     │  CardDatabase    │       │
│  └───────────┘     └───────────────┘     └──────────────────┘       │
│                                                                      │
└─────────────────────────────────────────────────────────────────────┘
```

---

## See Also

- [Architecture Overview](overview.md) - High-level architecture
- [Data Flow](data-flow.md) - Detailed data flow diagrams
- [Implementation Roadmap](../implementation/roadmap.md) - Development phases
