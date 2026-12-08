# Technical Debt & Architectural Audit

**Date:** February 21, 2026  
**Auditor:** Architecture Review (Senior Rust Systems Architect)  
**Codebase Version:** Post-Phase 4 (Session Tracking Complete)  
**Test Count:** 291 tests passing, clippy clean

---

## Executive Summary

**Overall Architecture Health: 8/10 - SOLID with specific improvement areas**

The codebase demonstrates mature Rust architecture with excellent separation of concerns. The async channel-based communication between tokio (background processing) and GTK4 (main thread) is exemplary. The `GameController` extraction and nested `UiCommand` enums show iterative architectural improvements. The primary technical debt centers around error handling robustness and remaining UI-layer coupling.

### Key Strengths
- Clean `core/` → `services/` → `ui/` layering with minimal cross-dependencies
- `GameController` successfully extracted from UI, enabling testable game logic
- Nested `UiCommand` enum for domain separation (`Game`, `HeroPicking`, `Window`, `Opponent`, `Composition`)
- Bounded channel (capacity 1000) provides backpressure during catchup
- No deadlock risk - unidirectional channel flow with single ownership patterns

### Critical Gaps
- 4 `expect()` calls in hot paths that could panic in production
- `main.rs` message handler at 500+ lines with state management logic
- Regex compilation at startup uses `unwrap()` (12 instances in `log_parser.rs`)
- No API retry logic for HSReplay calls

---

## Architecture Overview

```
┌─────────────────────────────────────────────────────────────────┐
│                       main.rs (Orchestration)                    │
│  - GTK Application lifecycle                                     │
│  - UiMessageHandler integration                                  │
│  - Screenshot capture coordination                              │
└─────────────────────────────────────────────────────────────────┘
                              │
              ┌───────────────┴────────────────┐
              ▼                                ▼
┌─────────────────────────┐      async_channel     ┌─────────────────────────┐
│    Tokio Runtime        │      (bounded:1000)    │      GTK4 Main Loop     │
│    (background thread)  │  ──────────────────►   │                         │
├─────────────────────────┤      UiCommand enum    ├─────────────────────────┤
│ - LogWatcher (notify)   │                        │ - OverlayManager        │
│ - LogParser (regex)     │                        │ - HeroPickingWindow     │
│ - GameController        │                        │ - CompositionWindow     │
│ - WindowDetector        │                        │ - ControlBarWindow      │
│ - HSReplayClient (API)  │                        │ - OpponentListWindow    │
│ - CardDatabase          │                        │ - ViewModels (atomic)   │
└─────────────────────────┘                        └─────────────────────────┘
              │                                                │
              ▼                                                ▼
┌─────────────────────────┐                        ┌─────────────────────────┐
│    controller.rs        │                        │    *_viewmodel.rs       │
│    GameController       │                        │    Arc<RwLock<VM>>      │
│    - GameState (owned)  │                        │    - AtomicU32 (turn)   │
│    - process_event()    │                        │    - AtomicBool (state) │
│    - StateChange enum   │                        │    - RwLock (complex)   │
└─────────────────────────┘                        └─────────────────────────┘
```

---

## Pillar 1: State Management & Concurrency

### Strengths

| Pattern | Implementation | Location | Risk |
|---------|----------------|----------|------|
| Channel-based communication | `async_channel::bounded(1000)` | `viewmodel.rs:301-302` | None |
| Atomic UI state | `AtomicU32`, `AtomicBool` | `viewmodel.rs:199-201` | None |
| RwLock for complex viewmodels | `Arc<RwLock<HeroPickingViewModel>>` | `main.rs:134` | Low |
| Single ownership | `GameState` owned by `GameController` | `controller.rs:112` | None |
| No shared mutable state | Controller processes events serially | `controller.rs:186-243` | None |

### Deadlock Analysis: **SAFE**

The architecture is inherently deadlock-free:

1. **Unidirectional flow**: Tokio → GTK only (no backward channel)
2. **Single writer**: `GameController` is the only writer to `GameState`
3. **Read-heavy locks**: ViewModels use `RwLock` with infrequent writes
4. **Bounded backpressure**: `send_blocking()` blocks tokio, `recv().await` is non-blocking

---

## Pillar 2: Coupling & Cohesion

### Module Coupling Analysis

| Module | Dependencies | Coupling Score | Notes |
|--------|--------------|----------------|-------|
| `core/` | None external | **Excellent** | Pure domain logic |
| `services/log_parser.rs` | `core::game_tag`, `core::entity` | **Excellent** | No UI deps |
| `services/log_watcher.rs` | `tokio`, `notify` | **Excellent** | Platform-specific, isolated |
| `controller.rs` | `core/*`, `services/log_parser` | **Excellent** | UI-agnostic |
| `ui/viewmodel.rs` | `services/log_parser::HeroChoice` | **Good** | Minor service leak |
| `ui/panels/*.rs` | GTK4, viewmodels | **Good** | Widget-specific |
| `main.rs` | Everything | **Poor** | Orchestration blob |

### ~~Critical Issue: main.rs Message Handler Complexity~~ **RESOLVED (Feb 21)**

**Original Problem:** `main.rs:438-846` (408 lines in async closure)

**Resolution:** Extracted to `UiMessageHandler` struct in `src/ui/message_handler.rs`:
- Clean handler methods for each `UiCommand` category
- State tracking (`hs_running`, `bg_active`) encapsulated in handler
- Screenshot storage, opponent popup, database recording all properly isolated
- main.rs reduced from ~850 lines in activate handler to ~130 lines

### UI Framework Portability Assessment

**Current Score: 6/10 (Improved from 4/10)**

With `GameController` extraction, switching UI frameworks is now feasible:

| Component | Portable? | Effort to Port |
|-----------|-----------|----------------|
| `core/*` | **Yes** | 0 - Pure Rust |
| `services/*` | **Yes** | 0 - Platform-agnostic |
| `controller.rs` | **Yes** | 0 - Returns `StateChange` |
| `UiCommand` enum | **Partial** | Low - `WindowGeometry` needs abstraction |
| `*_viewmodel.rs` | **Partial** | Medium - some GTK assumptions |
| `ui/panels/*.rs` | **No** | Full rewrite |
| `main.rs` | **No** | Full rewrite |

---

## Pillar 3: Data Modeling

### Strengths

#### 1. BgPhase Enum with Behavior (Excellent)

```rust
// core/game_state.rs:9-32
pub enum BgPhase {
    None, Connecting, HeroSelection, Recruit, Combat, GameOver,
}

impl BgPhase {
    pub fn is_in_game(&self) -> bool {
        matches!(self, Self::HeroSelection | Self::Recruit | Self::Combat)
    }
}
```

#### 2. StateChange Enum for Controller Output (Excellent)

```rust
// controller.rs:36-104
pub enum StateChange {
    GameStarted,
    GameEnded { placement: Option<i32>, hero_card_id: Option<String>, duration_secs: Option<u64> },
    TurnAdvanced(u32),
    HeroSelectionStarted,
    RecruitStarted,
    CombatStarted { next_opponent_id: Option<i32> },
    HeroChoicesAvailable { choices: Vec<HeroChoice> },
    HeroSelected { entity_id: u32, card_id: String },
    OpponentListUpdated { player_numbers: Vec<i32>, player_names: HashMap<i32, String> },
    LocalPlayerIdentified { entity_id: i32, account_hi: u64, account_lo: u64 },
    PlayerHealthChanged { player_number: i32, health: i32 },
}
```

This is the **correct pattern**: Controller emits domain events, adapter maps to UI messages.

#### 3. Nested UiCommand Enum (Good)

```rust
// ui/viewmodel.rs
pub enum UiCommand {
    Game(GameCommand),
    HeroPicking(HeroPickingCommand),
    Window(WindowCommand),
    Opponent(OpponentCommand),
    Composition(CompositionCommand),
}
```

**~20 variants** organized into 5 domain categories - much better than a flat enum.

#### 4. GameTag with Unknown Variant (Good)

```rust
// core/game_tag.rs
pub enum GameTag {
    Zone, Health, Taunt, /* ... */
    Unknown(i32),  // Captures unrecognized tags for forward compatibility
}
```

### ~~Concern: LogEvent Enum Still Flat~~ **RESOLVED (Feb 21)**

**Original Problem:** 11 variants in one flat enum that would become unwieldy as BG mechanics grow.

**Resolution:** Refactored to nested domain-specific sub-enums:

```rust
pub enum LogEvent {
    Lifecycle(LifecycleEvent),  // CreateGame, GameEntity
    Entity(EntityEvent),        // Full, Show, TagChange
    Player(PlayerEvent),        // Player, HeroChoicesAvailable, HeroSelected
    Block(BlockEvent),          // Start, End
    Unknown(String),
}

pub enum LifecycleEvent {
    CreateGame { game_entity_id: EntityId },
    GameEntity { entity_id: EntityId, tags: Vec<(GameTag, i32)> },
}

pub enum EntityEvent {
    Full { entity_id: EntityId, card_id: Option<String>, tags: Vec<(GameTag, i32)> },
    Show { entity_id: EntityId, card_id: String, tags: Vec<(GameTag, i32)> },
    TagChange { entity_id: EntityId, tag: GameTag, value: i32 },
}

pub enum PlayerEvent {
    Player { entity_id: EntityId, player_id: i32, name: String, account_hi: Option<u64>, account_lo: Option<u64> },
    HeroChoicesAvailable { choices: Vec<HeroChoice> },
    HeroSelected { entity_id: EntityId, card_id: String },
}

pub enum BlockEvent {
    Start { block_type: String, entity_id: EntityId },
    End,
}
```

All 299 tests pass with this refactor. The architecture is now ready for Phase 6+ expansion.

---

## Pillar 4: Error Handling & Resilience

### Strengths

| Feature | Implementation | Location |
|---------|----------------|----------|
| Log file rotation | Detects truncation, resets position | `log_watcher.rs:358-362` |
| Session folder rotation | Detects new Hearthstone folders | `log_watcher.rs:47-49` |
| Mid-game recovery | Backward scan for CREATE_GAME | `log_watcher.rs:146-267` |
| Parse failures | Silent skip, no crash | `log_parser.rs:202-208` |
| API errors | Graceful degradation, shows error UI | `main.rs:1001-1008` |
| Game state recovery | Recovers from false GameOver | `controller.rs:407-419` |

### Critical Issue: Panicking Code in Hot Paths

| File | Line | Code | Severity |
|------|------|------|----------|
| `main.rs` | 60 | `expect("Failed to create log file")` | **Low** (startup) |
| `main.rs` | 150 | `expect("Failed to create tokio runtime")` | **Low** (startup) |
| `main.rs` | 895 | `expect("Could not get default display")` | **Low** (startup) |
| `main.rs` | 1230 | `expect("bg_turn should never be negative")` | **MEDIUM** (hot path) |
| `log_parser.rs` | 245 | `expect("current_entity was Some")` | **LOW** (invariant) |

The `main.rs:1230` case is particularly concerning:

```rust
// Current (can panic if bg_turn is somehow negative)
let turn = u32::try_from(controller.state().bg_turn())
    .expect("bg_turn should never be negative");

// Safe alternative
let turn = controller.state().bg_turn().max(0) as u32;
```

### Critical Issue: Regex Compilation at Startup

**Location:** `log_parser.rs:108-170`

```rust
lazy_static! {
    static ref CREATE_GAME_RE: Regex = Regex::new(r"CREATE_GAME").unwrap();
    static ref GAME_ENTITY_RE: Regex = Regex::new(r"GameEntity EntityID=(\d+)").unwrap();
    // ... 10 more unwrap() calls
}
```

**Impact:** Low - these are compile-time constants that should never fail. However, they violate Rust best practices.

**Recommendation:** Use `once_cell::Lazy` with `Regex::new().expect("hardcoded regex")` for clearer intent.

### API Error Handling: Fire-and-Forget

**Location:** `main.rs:923-930`

```rust
if card_id_to_dbf_id.is_empty() {
    warn!("Could not resolve any hero card IDs...");
    let _ = tx.send(UiCommand::HeroPicking(HeroPickingCommand::StatsError { ... })).await;
    return;  // No retry
}
```

**Impact:** If the card database fails to load, hero stats are permanently unavailable for that session.

**Recommendation:** Add exponential backoff retry for API calls:
```rust
async fn fetch_with_retry<T, F, Fut>(f: F, max_retries: u32) -> Result<T>
where
    F: Fn() -> Fut,
    Fut: Future<Output = Result<T>>,
{
    for attempt in 0..max_retries {
        match f().await {
            Ok(result) => return Ok(result),
            Err(e) if attempt < max_retries - 1 => {
                let delay = Duration::from_millis(100 * 2u64.pow(attempt));
                tokio::time::sleep(delay).await;
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}
```

---

## Prioritized Refactoring Recommendations

### Priority 1: Extract Message Handler from main.rs (HIGH)

**Problem:** 408-line async closure in main.rs handles all UI messages.

**Solution:** Create `UiMessageHandler` struct:

```rust
// src/ui/message_handler.rs
pub struct UiMessageHandler {
    overlay: Rc<OverlayManager>,
    hero_window: Rc<HeroPickingWindow>,
    composition_window: Rc<CompositionGuidesWindow>,
    control_bar: Rc<ControlBarWindow>,
    opponent_list: Rc<OpponentListWindow>,
    opponent_popup: Rc<OpponentBoardPopup>,
    screenshot_storage: RefCell<Option<ScreenshotStorage>>,
    current_geometry: RefCell<Option<WindowGeometry>>,
    database: Option<Arc<Mutex<Database>>>,
    session_id: Option<i64>,
    
    // State
    hs_running: Cell<bool>,
    bg_active: Cell<bool>,
}

impl UiMessageHandler {
    pub fn handle(&self, message: UiCommand, hero_vm: &Arc<RwLock<HeroPickingViewModel>>, /* ... */) {
        match message {
            UiCommand::Window(cmd) => self.handle_window(cmd),
            UiCommand::Game(cmd) => self.handle_game(cmd),
            UiCommand::HeroPicking(cmd) => self.handle_hero_picking(cmd, hero_vm),
            UiCommand::Opponent(cmd) => self.handle_opponent(cmd),
            UiCommand::Composition(cmd) => self.handle_composition(cmd),
            UiCommand::Session(cmd) => self.handle_session(cmd),
        }
    }
    
    fn handle_window(&self, cmd: WindowCommand) {
        // 70 lines of window handling extracted here
    }
    // ... etc
}
```

**Benefits:**
- Testable (mock dependencies)
- Clear single responsibility
- Reduces main.rs by ~350 lines

**Effort:** ~4-6 hours

---

### Priority 2: Audit and Fix expect()/unwrap() Calls (HIGH)

**Problem:** 4 panicking calls in non-startup code paths.

**Solution:** Replace with defensive alternatives:

```rust
// main.rs:1230 - CRITICAL
// Before:
let turn = u32::try_from(controller.state().bg_turn())
    .expect("bg_turn should never be negative");

// After:
let turn = controller.state().bg_turn().max(0) as u32;
```

```rust
// log_parser.rs:245 - LOW (but could use safer pattern)
// Before:
let entity = self.current_entity.take().expect("current_entity was Some");

// After (defensive):
let Some(entity) = self.current_entity.take() else {
    warn!("current_entity was None when expected");
    return None;
};
```

**Effort:** ~1-2 hours

---

### Priority 3: Add API Retry Logic (MEDIUM)

**Problem:** HSReplay API calls fail silently with no retry.

**Solution:** Add retry wrapper with exponential backoff:

```rust
// src/services/api/retry.rs
pub struct RetryConfig {
    pub max_attempts: u32,
    pub initial_delay_ms: u64,
    pub max_delay_ms: u64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            initial_delay_ms: 500,
            max_delay_ms: 5000,
        }
    }
}

pub async fn with_retry<T, E, F, Fut>(config: &RetryConfig, operation: F) -> Result<T, E>
where
    F: Fn() -> Fut,
    Fut: Future<Output = Result<T, E>>,
    E: std::fmt::Display,
{
    let mut delay = config.initial_delay_ms;
    
    for attempt in 1..=config.max_attempts {
        match operation().await {
            Ok(result) => return Ok(result),
            Err(e) if attempt < config.max_attempts => {
                warn!("API call failed (attempt {}/{}): {}", attempt, config.max_attempts, e);
                tokio::time::sleep(Duration::from_millis(delay)).await;
                delay = (delay * 2).min(config.max_delay_ms);
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}
```

**Effort:** ~2-3 hours

---

### Priority 4: Split LogEvent Enum (LOW - Phase 5+)

**Problem:** Flat enum will become unwieldy as mechanics grow.

**Solution:** Group into nested enums:

```rust
pub enum LogEvent {
    Lifecycle(LifecycleEvent),
    Entity(EntityEvent),
    Player(PlayerEvent),
    Unknown(String),
}

pub enum LifecycleEvent {
    CreateGame { game_entity_id: EntityId },
    GameEntity { entity_id: EntityId, tags: Vec<(GameTag, i32)> },
    BlockStart { block_type: String, entity_id: EntityId },
    BlockEnd,
}

pub enum EntityEvent {
    Full { entity_id: EntityId, card_id: Option<String>, tags: Vec<(GameTag, i32)> },
    Show { entity_id: EntityId, card_id: String, tags: Vec<(GameTag, i32)> },
    TagChange { entity_id: EntityId, tag: GameTag, value: i32 },
}

pub enum PlayerEvent {
    Player { entity_id: EntityId, player_id: i32, name: String, account_hi: Option<u64>, account_lo: Option<u64> },
    HeroChoicesAvailable { choices: Vec<HeroChoice> },
    HeroSelected { entity_id: EntityId, card_id: String },
}
```

**Effort:** ~2-3 hours (+ test updates)

---

## Summary Table

| Issue | Severity | Effort | Phase | Status |
|-------|----------|--------|-------|--------|
| Extract GameController | High | 4-6h | Phase 3 | **Done** (Feb 15) |
| Bounded channel | Medium | 30m | Phase 4 | **Done** (Feb 18) |
| Split UiMessage enum | Medium | 2-3h | Phase 4 | **Done** (Feb 18) |
| Extract UiMessageHandler | High | 4-6h | Phase 5 | **Done** (Feb 21) |
| Audit expect/unwrap | High | 1-2h | Phase 5 | **Done** (Feb 21) |
| API retry logic | Medium | 2-3h | Phase 5 | **Done** (Feb 21) |
| Split LogEvent enum | Low | 2-3h | Phase 5 | **Done** (Feb 21) |
| Remove SQLite database | Low | 1-2h | Phase 5 | **Done** (Feb 21) |

---

## When to Address

### Before Phase 5 (Combat Simulator)
- [x] Audit expect/unwrap calls - prevents production panics (Done Feb 21)
- [x] Add API retry logic (Done Feb 21)
- [x] Extract UiMessageHandler - combat sim will add many new UI events (Done Feb 21)
- [x] Split LogEvent enum - combat sim needs detailed entity tracking (Done Feb 21)

### Phase 7 (Polish & Distribution)
- [ ] Add structured logging with log levels
- [ ] Profile and optimize hot paths

---

## Conclusion

The architecture is **fundamentally sound** for its current scope. The GameController extraction was the most important refactor - it enables testable game logic and provides a clean separation between parsing, state management, and UI.

**Key architectural wins:**
1. Unidirectional data flow (tokio → channel → GTK)
2. Single ownership of GameState
3. Nested UiCommand enum for domain organization
4. 291 tests with 91%+ coverage

**Completed tech debt items:**
1. ~~Split LogEvent enum~~ **Done** (Feb 21) - Refactored to nested `LifecycleEvent`, `EntityEvent`, `PlayerEvent`, `BlockEvent` sub-enums
2. ~~SQLite database~~ **Removed** (Feb 21) - Database complexity eliminated, session tracking removed

The codebase is well-positioned for Phase 5 (Combat Simulator) development.

---

## Win-Chances Accuracy Gaps (Sep 20 2026 — Fix 4 diagnosis)

Verified against the live session of Sep 20 (7 games replayed with
`examples/diag_fix4.rs`, 11 scorably decided combats; 0 hits, all misses
`W ≈100%` predicted but LOST clearly — incl. the reported turn-4
`local 2 minions [10/7 …] vs opp 4 minions [BG31_801 1/1 …]` combat):

**Diagnosis.** At the dispatch point the mapper's snapshot is NOT stale and
no parser/mapper bug was found: the opponent's board entities at dispatch
match the log's reveal values exactly (SHOW_ENTITY / fresh combat copies,
e.g. Forest Rover 1/1, Intrepid Botanist 3/4, 2× Prodigious Tusker 2/5).
Local side likewise matched (Tusked Camper 10/7 + Intrepid Botanist 5/4).
The miss is a **known v1 sim-input gap** — the static-board prediction
cannot see these mechanics, which systematically under-represent a
*scaling* opponent (the sim is optimistic exactly while the visible board
favors the user):

1. **Start-of-combat effects** applied after our snapshot: trinket
   "ALL Will Burn!" (+2 ATK to *all* minions at combat start — confirmed in
   the log: every combat minion's ATK ticked up at MAIN_START), hero powers,
   trinket spellcraft.
2. **Per-player "this game" carry-over buffs** (e.g. Forest Rover/Beetle
   buffs, stored on player-entity tags, not on the mapped minions).
3. **In-combat scaling** the sim can't model from static tags — Rally /
   Prodigious Tusker blood-gem generation (+2/+2 per attack), deathrattle
   beetle resummons with those buffs.
4. **Enchantment entities not merged** into mapped stats.

**Mitigation (Fix 4, no number-hacking):** the UI renders extreme
predictions honestly as `>99%` / `<1%` (never a naked 100.0%), and the
replay verification tool `examples/diag_fix4.rs` compares predicted W/T/L
against the actual outcome (hero hp deltas between CombatStarted and the
next RecruitStarted) and reports the session hit rate. Gap categories above
fund future accuracy work (v2 sim input: player tags + enchantment merge +
trinket/hero-power effects).

### Fix 10 — enchantment merge shipped, remaining v1 gaps unchanged (2026-09-21)

The Sep-21 18:41Z session (hero Threeeggs/Persistent Poet, user report:
"odds always say I'm losing but I'm not really losing all the time") was
audited with new `examples/diag_fix10.rs`. Findings and what shipped:

- The mapper now merges ATTACHED-enchantment stats and ships an
  `enchantments` pass-through (see docs/tasks.md FIX10). This reaches both
  the sim dispatch and the popup tiles (shared `battle_input`).
- Empirically, at every dispatchable combat of this session the 87 attached
  enchantments carried **0** ATK/HEALTH stats (the game had already tagged
  the growth onto the minions' own tags via PTL TAG_CHANGEs before each
  dispatch) — so the merge is a correctness mechanism for the general case
  (buffs lingering on enchantments only, e.g. mid-shop waxed/token states)
  and a no-op for this session's dispatch snapshots.
- Still unmapped, and the probable source of the user-reported pessimism in
  *this* session: dispatch happens at combat start while BG spell-scaling
  (e.g. Fire-forged Evoker token growth at 20:46:10Z) happened during the
  combat itself; plus turn-13/15 "W100% actually LOST" replay misses, whose
  outcome extraction against a Duos/odd multi-combat log needs a better
  ground truth than hp deltas.

### ACC1 — trinkets + globalInfo mapped, hit rate unchanged on replay (2026-09-22)

`build_battle_input` now ships, for both sides:

- **`trinkets`** — equipped trinkets (CARDTYPE `BATTLEGROUND_TRINKET` entities
  in PLAY) with card id + `scriptDataNum1/2/6`, so the simulator's
  start-of-combat trinket semantics (e.g. "All Will Burn!" +2 ATK) can apply.
  Enabler: the parser now handles `CHANGE_ENTITY` (in-place card-id
  transformation) — trinket pickup renames the `BG30_Trinket_1st/2nd`
  placeholder in place, so the entity previously kept its placeholder card id
  forever. `CHANGE_ENTITY` also fixes golden minion upgrades (e.g. Bonker).
  `BG30_Trinket_1st/2nd` placeholders (pre-pickup combats) are excluded: no
  simulator semantics.
- **`globalInfo`** — per-player counters carried as tags on the PLAYER entity,
  mapped by a verified table (numeric id + log name → sim field): gold spent,
  pirates/beasts summoned, pirates played, spells cast, tavern spell
  ATK/HEALTH buffs, magnetize, deathrattles/battlecries triggered, mrrgltons
  played, back-to-back, blood-gem/pirate/elemental/volumizer buff values
  (the latter five only when a session actually carries them).
  Enabler: `TAG_CHANGE Entity=<battleTag> tag=… value=…` lines — the ONLY
  carrier of these counter updates — were previously dropped entirely by the
  parser (TAG_CHANGE_RE matched only bracketed-id/numeric/GameEntity forms);
  now parsed (`TagChangeNamed`) and resolved via a battle-tag registry built
  from `GameState.DebugPrintGame() - PlayerID=N, PlayerName=<tag>` lines.

Also `CARDTYPE value=BATTLEGROUND_TRINKET` (= 44) now parses instead of
collapsing to 0. Hero powers, quests/anomalies and `validTribes` remain
deliberately unmapped (unchanged policy).

**Measured (diag_fix4 replays, Sep 20–22 session logs):** hit rate on
scorable combats is unchanged — 1/6 (2008_53), 0/2 (2232), 0/11 (1429),
same misses before/after. One combat's overconfidence improved (W 98.2% →
82.9%, still a miss); 3 previously-undispatchable combats in the 0922
session became dispatchable via CHANGE_ENTITY card-id fixes. The dominant
miss pattern (W≈100% predicted but LOST, session 1429) predates this change
identically in the baseline run — its cause is the static-snapshot vs
in-combat-scaling gap (item 3 above), not missing trinket/globalInfo data.
Sidecar accepted every payload (0 sim failures → all shipped trinket card
ids pass the card-DB validation).

**Known gaps after ACC1:** golden trinkets ship the base cardId (PREMIUM=1
not reflected — sim side has no `_G` trinket card ids in the card DB);
opponent/globalInfo counters can lag within a turn (entity-block copies
update at leaderboard refresh); `BeastsSummonedThisCombat` (vs ThisGame) is
not derivable from logs; in-combat scaling remains unmapped.

### ACC2 — mid-combat re-simulation closed the in-combat-scaling gap (Sep 22 2026)

The last structural accuracy lever: odds are no longer a static pre-combat
snapshot. Inside the watched-combat window (`CombatStarted` → `WatchedCombatEnded`,
the same window fix-8 established for panel timing), a debounced rerun
scheduler re-runs the simulation on board-affecting tag changes.

Design (production):
- **Window:** the PowerTaskList-watched-combat window only — reruns continue
  through the GameState phase flip back to Recruit (~1.3 s into combat)
  while the player is still watching, and hard-stop at `WatchedCombatEnded`.
- **Triggers:** `Damage`/`Atk`/`Health`/`Zone` tag changes on either
  participant's board minions or attached enchantments (never hero/player
  entities — hero damage cannot re-model the already-resolved fight); the
  triggerStream itself is the batch input since Power.log streams the
  fight's tag changes.
- **Budget:** one trigger per 2 s (starts at combat start, so the opening
  tag flood cannot fire an immediate rerun on top of the combat-start sim),
  hard cap of 4 per combat (each re-sim ≈0.5–0.8 s wall, ~4 s headroom in a
  40 s watched fight).
- **Fresh snapshot per rerun:** `build_battle_input` re-run against the
  CURRENT GameState with the same `is_dispatch_ready` gate; not-ready or
  mapper-error rebuilds are skipped silently (keep the previous odds).
- **Stale-id semantics:** every odds dispatch carries a monotonically
  increasing generation (the sidecar's `{"id":N}` protocol maps 1:1 onto
  it); a completed superseded generation is dropped, so with two
  overlapping ids only the LATEST result can update the viewmodel. The
  sidecar handles one job at a time and dispatches are serialized through
  its tokio Mutex, so generation order == job order.
- **Panel:** results update the numbers in place (`OddsCommand::Computed`
  in the Combat phase — no hide/flicker; verified by viewmodel test).
- **Board memory untouched:** rerun inputs are deliberately NOT recorded
  into `OpponentBoards` — the popup's "last seen board" stays the
  combat-start snapshot (odds-display-only).
- **Mapper validity mid-combat:** dead minions (mapped health ≤ 0, i.e.
  HEALTH+enchant−DAMAGE, still ZONE=PLAY for a while after dying) are now
  excluded in `board_info` generally — correct at combat start too (no-op)
  and required for every mid-combat rebuild. Config switch
  `mid_combat_reruns` (default ON) in the app config.json restores
  once-per-combat behavior when set to false.
- `examples/diag_acc2.rs` replays session logs emulating the cadence and
  prints baseline-vs-rerun accuracy per combat (see results below).

**Measured (diag_acc2 replays, Sep 20–22 sessions; contested = 45–55% commits
to no side, otherwise favored side must match actual):**

| session | scored | baseline | with reruns | notes |
|---|---|---|---|---|
| 1429 | 10 | 0/10 (0%) | 8/10 (80%) | the W≈100%-but-lost class; reruns hit 8 |
| 2232 | 2 | 0/2 (0%) | 2/2 (100%) | |
| 2008_53 | 3 | 1/3 (33%) | 3/3 (100%) | |
| 1328 | 1 | 0/1 | 1/1 | |
| 2148/0911/4305 | — | — | — | outcome not extractable (Duos ghost hp deltas, all "TIE") — skipped, same as ACC1/Fix-4 replays |

**Aggregate: 1/16 (6.3%) → 14/16 (87.5%).** The mechanism behaves exactly as
hypothesized: the W≈100%-predicted-but-LOST misses correspond to fights whose
boards had already decayed after the combat-start snapshot (the favored side
flipped and stayed flipped by the final mid-fight batch); a mid-fight rebuild
(batch t2–t4, 2–6 s in) sees what the pre-combat board cannot. The two
remaining rerun misses (10-combat session) still favored the wrong side at
their last rebuild — predicted W 73.1% and 60.2% but actually LOST — i.e. the
rider that made the fight turn is not (yet) visible in a mid-fight board
snapshot; the rebuild cadence itself is sound and these two are flagged for a
wider trigger window and/or a `WatchedCombatEnded`-based final snapshot.

**Known gaps after ACC2:** only Damage/Atk/Health/Zone tag streams trigger
reruns — changes that only counter-tick on PLAYER-entity counters without a
board-stat/zone delta will not fire between two trigger batches; the last
trigger can be up to 2 s stale at WatchedCombatEnded (no end-of-combat final
rerun); the two wrong-side-favored rerun misses need root-causing (probably
batch budget exhausted before the decisive scaling, or a stat/tag the mapper
doesn't see mid-fight); Duos/ghost ground truth still needs a better outcome
extraction than one-sided effective-health deltas.
