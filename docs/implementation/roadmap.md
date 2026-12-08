# Implementation Roadmap

This document outlines the development phases for the Linux Battlegrounds Tracker.

## Guiding Principles

1. **Incremental Development**: Each phase produces working, testable software
2. **Core First**: Build foundation before features
3. **Test Continuously**: Unit tests accompany all new code
4. **Document As You Go**: Update docs with implementation details

## Phase Overview

| Phase | Name | Duration | Key Deliverable |
|-------|------|----------|-----------------|
| 1 | Foundation | 2-3 weeks | Log parsing + basic game state |
| 2 | Overlays | 2-3 weeks | GTK4 overlay windows (Wayland) |
| 3 | API Integration | 1-2 weeks | HSReplay/Tier7 hero stats |
| 4 | Session Tracking | 1 week | Session stats + database |
| 5 | Simulator Core | 3-4 weeks | Basic combat simulation |
| 6 | Simulator Complete | 3-4 weeks | Full minion abilities |
| 7 | Polish | 2 weeks | UX improvements, edge cases |

**Total Estimated: 14-19 weeks**

---

## Phase 1: Foundation

**Goal:** Parse Power.log and track basic game state.

### Deliverables

1. **Rust project structure**
   - Cargo workspace setup
   - Core module hierarchy

2. **Log Parser**
   - File watching with `notify` crate
   - Line parsing with regex
   - Multi-line block handling
   - Unit tests with sample log files

3. **Entity System**
   - Entity struct with tag storage
   - EntityManager for game entities
   - GameTag enum (BG-relevant subset)

4. **Game State**
   - GameState struct
   - Phase detection (Hero Selection, Recruit, Combat)
   - Turn tracking
   - BG detection (is this a BG game?)

### Acceptance Criteria

- [ ] Can detect game start/end
- [ ] Can track current turn number
- [ ] Can identify hero selection phase
- [ ] Can track player health changes
- [ ] Can detect combat start/end
- [ ] Unit test coverage > 80%

### Technical Tasks

```
Phase 1 Tasks:
├── 1.1 Project Setup
│   ├── Initialize Cargo.toml with dependencies
│   ├── Create module structure (core/, services/, etc.)
│   ├── Setup logging (tracing crate)
│   └── Add CI with cargo test, clippy, fmt
│
├── 1.2 Log Watching
│   ├── Implement LogWatcherService
│   ├── Handle log rotation
│   ├── Test with mock file changes
│   └── Add integration test with real Power.log
│
├── 1.3 Log Parser
│   ├── Define LogEvent enum
│   ├── Implement regex patterns
│   ├── Handle CREATE_GAME
│   ├── Handle TAG_CHANGE
│   ├── Handle FULL_ENTITY / SHOW_ENTITY
│   ├── Handle BLOCK_START / BLOCK_END
│   └── Unit tests for each event type
│
├── 1.4 Entity System
│   ├── Define Entity struct
│   ├── Define GameTag enum
│   ├── Implement EntityManager
│   ├── Implement tag queries
│   └── Unit tests for entity operations
│
└── 1.5 Game State
    ├── Define GameState struct
    ├── Define BgPhase enum
    ├── Implement phase detection logic
    ├── Wire up to LogParser events
    └── Integration test: full game parsing
```

### Dependencies

```toml
[dependencies]
tokio = { version = "1", features = ["full"] }
notify = "6"
regex = "1"
lazy_static = "1"
thiserror = "1"
tracing = "0.1"
tracing-subscriber = "0.3"

[dev-dependencies]
tokio-test = "0.4"
```

---

## Phase 2: GTK4 Overlays

**Goal:** Display overlay windows on Wayland.

### Deliverables

1. **GTK4 Application Shell**
   - GtkApplication setup
   - Main window (settings/about)
   - Application lifecycle

2. **Overlay Window**
   - gtk4-layer-shell integration
   - Transparent, click-through window
   - Panel container system

3. **Basic Panels**
   - Turn counter panel
   - Session stats panel (placeholder)
   - Hero picking panel (placeholder, no API yet)

4. **ViewModel Layer**
   - Property notification system
   - UI update channels

### Acceptance Criteria

- [ ] Overlay appears over Hearthstone window
- [ ] Overlay is click-through (clicks pass to game)
- [ ] Turn counter updates in real-time
- [ ] Panels can be shown/hidden via config
- [ ] Works on Wayland with gtk4-layer-shell

### Technical Tasks

```
Phase 2 Tasks:
├── 2.1 GTK4 Setup
│   ├── Add GTK4 dependencies
│   ├── Create GtkApplication
│   ├── Setup glib async integration
│   └── Create main window stub
│
├── 2.2 Layer Shell Integration
│   ├── Add gtk4-layer-shell dependency
│   ├── Create OverlayWindow
│   ├── Configure layer (overlay level)
│   └── Implement click-through mode
│
├── 2.3 Panel System
│   ├── Define PanelType enum
│   ├── Create panel container
│   ├── Implement panel visibility toggle
│   └── Add basic CSS styling
│
├── 2.4 Turn Counter Panel
│   ├── Create TurnCounterViewModel
│   ├── Create TurnCounterPanel widget
│   ├── Connect to GameEvent::TurnChanged
│   └── Test real-time updates
│
├── 2.5 Coordinate System
│   ├── Implement game_to_screen conversion
│   ├── Handle resolution changes
│   └── Test positioning calculations
│
└── 2.6 ViewModel Infrastructure
    ├── Design property notification pattern
    ├── Create glib channel bridge
    └── Test cross-thread updates
```

### Dependencies

```toml
[dependencies]
gtk4 = "0.7"
gtk4-layer-shell = "0.2"
```

---

## Phase 3: API Integration (COMPLETE)

**Goal:** Fetch and display HSReplay/Tier7 hero statistics.

**Status:** Complete and verified (Feb 14 2026). Quest/Trinket picking moved to Phase 5.

### Deliverables

1. **HSReplay Client** ✅
   - OAuth token management (XDG data dir)
   - Trial token support for non-premium users
   - Error handling + retries with exponential backoff
   - Request deduplication and 5-second cache

2. **Tier7 Client** ✅
   - Hero stats endpoint (`get_hero_pick_stats`)
   - Hero guides endpoint (public fallback)

3. **Hero Picking UI** ✅
   - HeroPickingViewModel with state management
   - HeroPickingPanel GTK4 widget
   - Tier color coding (S=gold, A=green, B=blue, C=orange, D=red)
   - Loading/error state display
   - Async API fetch (non-blocking)

### Acceptance Criteria

- [x] Hero stats display during hero selection
- [x] Graceful handling of API errors

### Technical Tasks

```
Phase 3 Tasks:
├── 3.1 HTTP Client Setup
│   ├── Add reqwest dependency
│   ├── Create base client with retry logic
│   ├── Implement rate limiting
│   └── Add request/response logging
│
├── 3.2 HSReplay Client
│   ├── Implement authentication
│   ├── Create OAuth flow (optional)
│   └── Test with real API
│
├── 3.3 Tier7 Client ✅
│   ├── Implement get_hero_stats
│   ├── Parse JSON responses
│   └── Handle available_races parameter*
│
└── 3.4 Hero Picking ✅
    ├── Complete HeroPickingViewModel
    ├── Implement HeroPickingPanel
    ├── Add tier color coding
    ├── Add sorting by avg placement
    └── Test with live game

* See open-issues.md for available_races workaround
```

### Dependencies

```toml
[dependencies]
reqwest = { version = "0.11", features = ["json"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

---

## Phase 4: Session Tracking

**Goal:** Track and display session statistics.

### Deliverables

1. **SQLite Database**
   - Schema design + migrations
   - Game record storage
   - Session record storage

2. **Session ViewModel**
   - Complete implementation
   - Real-time stat updates
   - Session reset functionality

3. **Session Panel**
   - Stats display (avg placement, top4%, etc.)
   - Game history list
   - MMR change tracking

4. **Data Persistence**
   - Config file (JSON)
   - Database location (XDG)

### Acceptance Criteria

- [ ] Games saved to SQLite database
- [ ] Session stats update after each game
- [ ] Session persists across app restarts
- [ ] Session can be manually reset
- [ ] Config saved/loaded correctly

### Technical Tasks

```
Phase 4 Tasks:
├── 4.1 Database Setup
│   ├── Add rusqlite dependency
│   ├── Create schema.sql
│   ├── Implement migrations
│   └── Create Database struct
│
├── 4.2 Game Recording
│   ├── Create GameRecord struct
│   ├── Implement save_game
│   ├── Implement get_recent_games
│   └── Test persistence
│
├── 4.3 Session Tracking
│   ├── Complete SessionViewModel
│   ├── Implement stat calculations
│   ├── Add session persistence
│   └── Implement session reset
│
├── 4.4 Session Panel
│   ├── Create SessionPanel widget
│   ├── Add game history list
│   ├── Add stat labels
│   └── Style with CSS
│
└── 4.5 Configuration
    ├── Define Config struct
    ├── Implement load/save (serde_json)
    ├── Create settings UI
    └── Handle first-run setup
```

### Dependencies

```toml
[dependencies]
rusqlite = { version = "0.30", features = ["bundled"] }
directories = "5"
```

---

## Phase 5: Combat Simulator (Core)

**Goal:** Basic combat simulation without complex abilities.

### Deliverables

1. **Simulation Engine**
   - Board state representation
   - Basic attack resolution
   - Damage calculation

2. **Basic Keywords**
   - Taunt
   - Divine Shield
   - Windfury
   - Reborn (basic)

3. **Result Display**
   - BobsBuddyViewModel
   - BobsBuddyPanel
   - Win/Tie/Loss percentages

4. **Performance**
   - Multi-threaded simulation
   - Target: 10,000 iterations in <500ms

### Acceptance Criteria

- [ ] Simulates basic combat correctly
- [ ] Handles Taunt properly
- [ ] Handles Divine Shield properly
- [ ] Handles Windfury (double attack)
- [ ] Handles Reborn (respawn at 1 health)
- [ ] Results display in UI
- [ ] Performance target met

### Technical Tasks

```
Phase 5 Tasks:
├── 5.1 Simulation Types
│   ├── Create SimMinion struct
│   ├── Create SimulationState struct
│   ├── Create SimulationResult struct
│   └── Create CombatOutcome enum
│
├── 5.2 Combat Loop
│   ├── Implement attacker selection
│   ├── Implement defender selection
│   ├── Implement damage resolution
│   ├── Implement death checking
│   └── Implement win condition
│
├── 5.3 Basic Keywords
│   ├── Implement Taunt (force defender)
│   ├── Implement Divine Shield (absorb)
│   ├── Implement Windfury (extra attack)
│   ├── Implement Reborn (respawn)
│   └── Unit tests for each
│
├── 5.4 Parallelization
│   ├── Add rayon dependency
│   ├── Implement parallel iteration
│   ├── Aggregate results
│   └── Benchmark performance
│
├── 5.5 UI Integration
│   ├── Create BobsBuddyViewModel
│   ├── Create BobsBuddyPanel
│   ├── Add progress bars
│   ├── Add percentage labels
│   └── Add lethal warning
│
└── 5.6 Combat Detection
    ├── Detect combat start from logs
    ├── Extract board states
    ├── Extract opponent board*
    └── Trigger simulation

* Opponent board detection from logs only (limited)
```

### Dependencies

```toml
[dependencies]
rayon = "1"
rand = "0.8"
smallvec = "1"
```

---

## Phase 6: Combat Simulator (Complete)

**Goal:** Full minion ability support.

### Deliverables

1. **Deathrattles**
   - Spawn minions
   - Deal damage
   - Buff allies

2. **Start of Combat**
   - Stat buffs
   - Attack effects

3. **On Attack / On Damage**
   - Frenzy
   - Cleave
   - Overkill

4. **Auras**
   - Adjacent buffs
   - Board-wide effects

5. **Card Database Integration**
   - Load abilities from card data
   - Handle golden multipliers

### Acceptance Criteria

- [ ] All current BG minion abilities implemented
- [ ] Golden minions handled correctly
- [ ] Enchantments applied correctly
- [ ] Simulation accuracy comparable to Bob's Buddy
- [ ] Can update abilities via card database

### Technical Tasks

```
Phase 6 Tasks:
├── 6.1 Ability System
│   ├── Define DeathrattleEffect enum
│   ├── Define StartOfCombatEffect enum
│   ├── Define OnAttackEffect enum
│   ├── Define OnDamageEffect enum
│   └── Define AuraEffect struct
│
├── 6.2 Deathrattle Implementation
│   ├── Spawn minion effects
│   ├── Damage effects (random, adjacent)
│   ├── Buff effects
│   ├── Avenge effects
│   └── Unit tests
│
├── 6.3 Start of Combat
│   ├── Stat modification
│   ├── Summon effects
│   └── Unit tests
│
├── 6.4 On Attack / On Damage
│   ├── Frenzy trigger
│   ├── Cleave implementation
│   ├── Overkill implementation
│   └── Unit tests
│
├── 6.5 Auras
│   ├── Adjacent minion detection
│   ├── Aura application
│   ├── Aura removal on death
│   └── Unit tests
│
├── 6.6 Card Database
│   ├── Parse ability data from cards.json
│   ├── Map card_id to abilities
│   ├── Handle golden multipliers
│   └── Create update mechanism
│
└── 6.7 Accuracy Testing
    ├── Create test scenarios
    ├── Compare with known outcomes
    ├── Identify edge cases
    └── Document accuracy %
```

---

## Phase 7: Polish

**Goal:** Production-ready application.

### Deliverables

1. **UX Improvements**
   - Better panel styling
   - Animations/transitions
   - Keyboard shortcuts

2. **Settings UI**
   - Complete settings window
   - Panel position adjustment
   - Feature toggles

3. **Additional Features**
   - Minion tier guide
   - Composition guide
   - Turn timer

4. **Distribution**
   - AppImage packaging
   - Flatpak manifest
   - Installation docs

### Acceptance Criteria

- [ ] All panels properly styled
- [ ] Settings fully functional
- [ ] No known crash bugs
- [ ] Performance optimized
- [ ] Installation instructions complete
- [ ] README with screenshots

### Technical Tasks

```
Phase 7 Tasks:
├── 7.1 Styling
│   ├── Complete CSS theme
│   ├── Add animations
│   ├── Responsive panel sizing
│   └── High-DPI support
│
├── 7.2 Settings
│   ├── Complete settings window
│   ├── Panel position adjustment
│   ├── Feature toggles
│   ├── Hearthstone path selection
│   └── API key configuration
│
├── 7.3 Additional Panels
│   ├── Minion tier guide panel
│   ├── Composition guide panel
│   ├── Turn timer panel
│   └── Opponent tracker (limited)*
│
├── 7.4 Packaging & CI
│   ├── Add CI with cargo test, clippy, fmt (GitHub Actions)
│   ├── Create AppImage build
│   ├── Create Flatpak manifest
│   ├── Test on multiple distros
│   └── Create release workflow
│
├── 7.5 Documentation
│   ├── Complete README
│   ├── Add screenshots
│   ├── Installation guide
│   └── Troubleshooting guide
│
└── 7.6 X11 Fallback Support
    ├── Detect X11 vs Wayland environment
    ├── Implement X11 overlay window (non-layer-shell)
    ├── Handle click-through on X11
    └── Test on X11 session

* Opponent tracker limited to log-only info
```

---

## Milestone Summary

| Milestone | Phase | Key Feature | MVP? |
|-----------|-------|-------------|------|
| M1 | 1 | Log parsing works | Yes |
| M2 | 2 | Overlays display | Yes |
| M3 | 3 | Hero picking stats | Yes |
| M4 | 4 | Session tracking | No |
| M5 | 5 | Basic combat sim | No |
| M6 | 6 | Full combat sim | No |
| M7 | 7 | Production ready | No |

**MVP (Minimum Viable Product) = M3** ✅ Complete

After M3, users get:
- Real-time turn counter
- Hero picking recommendations

This provides immediate value while more complex features are developed.

---

## Risk Mitigation

### High Risk: Available Races Detection (RE-EVALUATED Sep 2026)

**Problem:** Cannot detect which races are in the current lobby without memory reading.

**Status after re-evaluation (see docs/analysis/memory-reading-linux.md):** Still not in the
logs (competitor hearthlinux confirms `validTribes` is absent), but it only degrades
simulation *accuracy*, not correctness. Shipping without it is viable.

**Mitigation:**
1. Phase 3: Default to all races for API calls (less accurate but functional)
2. Phase 5+: Ship simulator without races (log-only path, proven by hearthlinux)
3. Phase 7: Add manual race selection UI as workaround
4. Post-Phase 7: In-prefix Wine helper (HDT-style memory reader) — proven feasible:
   HDT incl. Bob's Buddy runs under Steam Proton

### Medium Risk: Opponent Board Detection (RESOLVED)

**Problem:** Full opponent board state may not be available from logs.

**Resolution:** The opponent board IS revealed in the log via SHOW_ENTITY at combat start
(both boards snapshot at the BOARD_VISUAL_STATE shop→combat transition). We already track
this in our own GameState — persist per-opponent snapshots in SQLite (see
docs/analysis/memory-reading-linux.md).

### Low Risk: gtk4-layer-shell Compatibility

**Problem:** Some Wayland compositors may not fully support layer-shell.

**Mitigation:**
1. Test on KDE, GNOME, Sway
2. Provide X11 fallback
3. Document compositor requirements

---

## Development Setup

```bash
# Prerequisites
sudo apt install libgtk-4-dev libadwaita-1-dev

# Rust toolchain
rustup default stable

# Clone and build
git clone <repo>
cd battlegrounds-tracker
cargo build

# Run tests
cargo test

# Run with log output
RUST_LOG=debug cargo run
```

---

## See Also

- [Architecture Overview](../architecture/overview.md)
- [Components](../architecture/components.md)
- [Data Flow](../architecture/data-flow.md)
- [Open Issues](../../open-issues.md)
