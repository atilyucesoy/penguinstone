# Architecture Overview

This document describes the architecture for the Linux Battlegrounds Tracker, a native Rust + GTK4 application for tracking Hearthstone Battlegrounds games.

## Design Goals

1. **Native Wayland Support**: First-class Wayland support via gtk4-layer-shell
2. **Resource Efficient**: Low CPU/memory footprint, suitable for running alongside games
3. **Modular Design**: Clean separation of concerns for maintainability
4. **Offline-First**: Core functionality works without network
5. **Extensible**: Easy to add new features and overlays

## Technology Stack

| Layer | Technology | Purpose |
|-------|------------|---------|
| Language | Rust | Memory safety, performance, modern tooling |
| UI Framework | GTK4 | Native Linux UI, Wayland support |
| Overlay | gtk4-layer-shell | Wayland overlay windows |
| Async Runtime | tokio | Async file watching, API calls |
| Serialization | serde + serde_json | Configuration, card data |
| HTTP Client | reqwest | HSReplay API integration |

## High-Level Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                        GTK4 Application                          │
├─────────────────────────────────────────────────────────────────┤
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────────────────┐  │
│  │   Overlay   │  │   Config    │  │      Main Window        │  │
│  │   Window    │  │   Window    │  │   (Settings/Stats)      │  │
│  └──────┬──────┘  └─────────────┘  └─────────────────────────┘  │
│         │                                                        │
├─────────┼────────────────────────────────────────────────────────┤
│         │              UI Layer (GTK4 Widgets)                   │
│  ┌──────┴──────────────────────────────────────────────────┐    │
│  │  Hero Picking │ Opponent List │ Bob's Buddy │ Guides    │    │
│  └──────────────────────────────────────────────────────────┘    │
├─────────────────────────────────────────────────────────────────┤
│                     ViewModel Layer                              │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────────────────┐  │
│  │  HeroPick   │  │ Composition │  │    BobsBuddy            │  │
│  │  ViewModel  │  │  ViewModel  │  │    ViewModel            │  │
│  └─────────────┘  └─────────────┘  └─────────────────────────┘  │
├─────────────────────────────────────────────────────────────────┤
│                      Service Layer                               │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────────────────┐  │
│  │  LogWatcher │  │  GameState  │  │    API Client           │  │
│  │  Service    │  │  Manager    │  │   (HSReplay/Tier7)      │  │
│  └──────┬──────┘  └──────┬──────┘  └───────────┬─────────────┘  │
│         │                │                      │                │
├─────────┼────────────────┼──────────────────────┼────────────────┤
│         │         Core Layer                    │                │
│  ┌──────┴──────┐  ┌──────┴──────┐  ┌───────────┴─────────────┐  │
│  │ Log Parser  │  │   Entity    │  │   Combat Simulator      │  │
│  │             │  │   System    │  │   (Bob's Buddy)         │  │
│  └─────────────┘  └─────────────┘  └─────────────────────────┘  │
├─────────────────────────────────────────────────────────────────┤
│                      Data Layer                                  │
│  ┌─────────────────────────────┐  ┌─────────────────────────┐  │
│  │          Config             │  │    Card Database        │  │
│  │          (JSON)             │  │    (HearthSim JSON)     │  │
│  └─────────────────────────────┘  └─────────────────────────┘  │
└─────────────────────────────────────────────────────────────────┘
```

## Module Structure

```
battlegrounds-tracker/
├── Cargo.toml
├── src/
│   ├── main.rs                 # Application entry point
│   ├── lib.rs                  # Library root
│   │
│   ├── app/                    # Application layer
│   │   ├── mod.rs
│   │   ├── application.rs      # GtkApplication setup
│   │   ├── config.rs           # Configuration management
│   │   └── state.rs            # Application state
│   │
│   ├── core/                   # Core logic (no UI dependencies)
│   │   ├── mod.rs
│   │   ├── log_parser/         # Power.log parsing
│   │   │   ├── mod.rs
│   │   │   ├── parser.rs       # Main parser
│   │   │   ├── patterns.rs     # Regex patterns
│   │   │   └── handlers.rs     # Line handlers
│   │   │
│   │   ├── entities/           # Entity system
│   │   │   ├── mod.rs
│   │   │   ├── entity.rs       # Entity struct
│   │   │   ├── tags.rs         # Game tags
│   │   │   └── player.rs       # Player entity
│   │   │
│   │   ├── game/               # Game state
│   │   │   ├── mod.rs
│   │   │   ├── state.rs        # GameState struct
│   │   │   ├── phase.rs        # Game phases
│   │   │   └── battlegrounds.rs # BG-specific state
│   │   │
│   │   └── simulation/         # Bob's Buddy
│   │       ├── mod.rs
│   │       ├── simulator.rs    # Combat simulator
│   │       ├── minion.rs       # Minion representation
│   │       ├── combat.rs       # Combat resolution
│   │       └── abilities.rs    # Minion abilities
│   │
│   ├── services/               # Background services
│   │   ├── mod.rs
│   │   ├── log_watcher.rs      # File watching service
│   │   ├── game_manager.rs     # Game lifecycle management
│   │   ├── api/                # API clients
│   │   │   ├── mod.rs
│   │   │   ├── hsreplay.rs     # HSReplay client
│   │   │   └── tier7.rs        # Tier7 client
│   │   └── card_database.rs    # Card data service
│   │
│   ├── viewmodels/             # UI state (no GTK types)
│   │   ├── mod.rs
│   │   ├── hero_picking.rs     # Hero selection VM
│   │   ├── composition.rs      # Composition guides VM
│   │   ├── bobs_buddy.rs       # Combat simulation VM (future)
│   │   ├── quest_picking.rs    # Quest selection VM (future)
│   │   └── trinket_picking.rs  # Trinket selection VM (future)
│   │
│   ├── ui/                     # GTK4 UI
│   │   ├── mod.rs
│   │   ├── overlay/            # Overlay window
│   │   │   ├── mod.rs
│   │   │   ├── window.rs       # Overlay window setup
│   │   │   ├── positioning.rs  # Coordinate calculations
│   │   │   └── panels/         # Individual panels
│   │   │       ├── mod.rs
│   │   │       ├── hero_picking.rs
│   │   │       ├── composition_guides.rs
│   │   │       ├── opponent_list.rs
│   │   │       └── ...
│   │   │
│   │   ├── main_window/        # Main application window
│   │   │   ├── mod.rs
│   │   │   ├── window.rs
│   │   │   └── settings.rs
│   │   │
│   │   └── widgets/            # Reusable widgets
│   │       ├── mod.rs
│   │       ├── minion_card.rs
│   │       ├── stat_bar.rs
│   │       └── ...
│   │
│   ├── data/                   # Data layer
│   │   ├── mod.rs
│   │   └── config.rs           # Configuration persistence
│   │
│   └── utils/                  # Utilities
│       ├── mod.rs
│       ├── coordinates.rs      # Screen coordinate math
│       └── platform.rs         # Platform detection
│
├── data/                       # Static data files
│   └── cards.json              # Card database (cached from HearthstoneJSON)
│
└── resources/                  # GTK resources
    ├── style.css               # Application styles
    └── icons/                  # UI icons
```

## Key Design Patterns

### 1. Message-Based Communication

Components communicate via channels, enabling loose coupling:

```rust
// Event types for inter-component communication
pub enum GameEvent {
    GameStarted(GameStartInfo),
    TurnChanged(u32),
    PhaseChanged(GamePhase),
    EntityCreated(Entity),
    EntityUpdated { id: i32, tag: GameTag, value: i32 },
    CombatStarted(CombatInfo),
    GameEnded(GameEndInfo),
}

// Services publish events
pub struct LogWatcherService {
    event_tx: broadcast::Sender<GameEvent>,
}

// ViewModels subscribe to events
impl HeroPickingViewModel {
    pub fn new(event_rx: broadcast::Receiver<GameEvent>) -> Self {
        // Subscribe and react to events
    }
}
```

### 2. Reactive ViewModels

ViewModels expose observable state that UI components bind to:

```rust
use gtk4::glib;

#[derive(Default)]
pub struct HeroPickingViewModel {
    // Observable properties
    heroes: RefCell<Vec<HeroStats>>,
    visible: Cell<bool>,
    
    // Signal for property changes
    notify_handlers: RefCell<Vec<Box<dyn Fn()>>>,
}

impl HeroPickingViewModel {
    pub fn set_heroes(&self, heroes: Vec<HeroStats>) {
        *self.heroes.borrow_mut() = heroes;
        self.notify("heroes");
    }
    
    pub fn connect_notify<F: Fn() + 'static>(&self, f: F) {
        self.notify_handlers.borrow_mut().push(Box::new(f));
    }
}
```

### 3. Trait-Based Abstraction

Platform-specific code hidden behind traits:

```rust
// Abstract overlay positioning
pub trait OverlayPositioner {
    fn get_game_rect(&self) -> Option<Rectangle>;
    fn set_overlay_position(&self, rect: Rectangle);
    fn set_click_through(&self, enabled: bool);
}

// X11 implementation
pub struct X11Positioner { ... }

// Wayland implementation  
pub struct WaylandPositioner { ... }

// Factory function
pub fn create_positioner() -> Box<dyn OverlayPositioner> {
    if std::env::var("WAYLAND_DISPLAY").is_ok() {
        Box::new(WaylandPositioner::new())
    } else {
        Box::new(X11Positioner::new())
    }
}
```

### 4. State Machine for Game Phases

Game state transitions managed explicitly:

```rust
#[derive(Debug, Clone, PartialEq)]
pub enum BattlegroundsPhase {
    NotInGame,
    HeroSelection,
    Combat,
    Recruit,
    GameOver,
}

impl BattlegroundsPhase {
    pub fn transition(&self, event: &GameEvent) -> Option<BattlegroundsPhase> {
        match (self, event) {
            (NotInGame, GameEvent::GameStarted(_)) => Some(HeroSelection),
            (HeroSelection, GameEvent::PhaseChanged(Phase::Recruit)) => Some(Recruit),
            (Recruit, GameEvent::PhaseChanged(Phase::Combat)) => Some(Combat),
            (Combat, GameEvent::PhaseChanged(Phase::Recruit)) => Some(Recruit),
            (_, GameEvent::GameEnded(_)) => Some(NotInGame),
            _ => None,
        }
    }
}
```

## Concurrency Model

### Async Tasks

```
┌─────────────────────────────────────────────────────────────┐
│                      Main Thread (GTK)                       │
│  ┌─────────────────────────────────────────────────────┐    │
│  │                   UI Event Loop                      │    │
│  │  - Widget updates                                    │    │
│  │  - User interactions                                 │    │
│  │  - Receives updates from tokio runtime               │    │
│  └─────────────────────────────────────────────────────┘    │
└─────────────────────────────────────────────────────────────┘
                              │
                              │ glib::spawn_future_local()
                              ▼
┌─────────────────────────────────────────────────────────────┐
│                    Tokio Runtime Thread                      │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────────────┐  │
│  │ Log Watcher │  │ API Client  │  │ Combat Simulation   │  │
│  │   Task      │  │   Task      │  │      Task           │  │
│  └─────────────┘  └─────────────┘  └─────────────────────┘  │
└─────────────────────────────────────────────────────────────┘
```

### Thread Safety

```rust
// Shared state wrapped in appropriate synchronization
pub struct AppState {
    // Read-heavy, write-rarely: RwLock
    game_state: RwLock<GameState>,
    
    // Frequently updated: Mutex
    entity_cache: Mutex<HashMap<i32, Entity>>,
    
    // Thread-safe channel for events
    event_tx: broadcast::Sender<GameEvent>,
}

// Clone-friendly handle for sharing
#[derive(Clone)]
pub struct AppStateHandle(Arc<AppState>);
```

## Data Flow

### Log Parsing Pipeline

```
Power.log file
      │
      ▼
┌─────────────────┐
│  File Watcher   │  (notify crate)
│  (inotify)      │
└────────┬────────┘
         │ New lines
         ▼
┌─────────────────┐
│   Log Parser    │  Regex matching, line classification
└────────┬────────┘
         │ Parsed events
         ▼
┌─────────────────┐
│ Entity Manager  │  Entity creation/updates
└────────┬────────┘
         │ State changes
         ▼
┌─────────────────┐
│  Game Manager   │  Phase transitions, game lifecycle
└────────┬────────┘
         │ GameEvents
         ▼
┌─────────────────┐
│   ViewModels    │  UI state updates
└────────┬────────┘
         │ Property changes
         ▼
┌─────────────────┐
│   GTK Widgets   │  Visual updates
└─────────────────┘
```

### API Integration Flow

```
User enters hero selection
         │
         ▼
┌─────────────────────┐
│ HeroPickingViewModel│
│ requests stats      │
└──────────┬──────────┘
           │
           ▼
┌─────────────────────┐
│   Tier7ApiClient    │
│   GET /hero-stats   │
└──────────┬──────────┘
           │ HTTP request
           ▼
┌─────────────────────┐
│   HSReplay/Tier7    │
│      Server         │
└──────────┬──────────┘
           │ JSON response
           ▼
┌─────────────────────┐
│ Parse & transform   │
│ to HeroStats        │
└──────────┬──────────┘
           │
           ▼
┌─────────────────────┐
│ Update ViewModel    │
│ notify UI           │
└──────────┬──────────┘
           │
           ▼
┌─────────────────────┐
│ GTK redraws panel   │
└─────────────────────┘
```

## Configuration

### Config File Location

Following XDG Base Directory Specification:

```
~/.config/battlegrounds-tracker/config.json
~/.local/share/battlegrounds-tracker/
    ├── cards.json        # Card database cache
    └── screenshots/      # Opponent board screenshots
```

### Config Structure

```rust
#[derive(Debug, Serialize, Deserialize)]
pub struct Config {
    // General
    pub hearthstone_path: PathBuf,
    pub language: String,
    
    // Overlay
    pub overlay: OverlayConfig,
    
    // Features
    pub features: FeaturesConfig,
    
    // API
    pub hsreplay: HsReplayConfig,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct OverlayConfig {
    pub enabled: bool,
    pub opacity: f64,
    pub scale: f64,
    pub hero_picking_position: Position,
    pub session_panel_position: Position,
    // ...
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FeaturesConfig {
    pub hero_picking_stats: bool,
    pub session_recap: bool,
    pub bobs_buddy: bool,
    pub turn_counter: bool,
    // ...
}
```

## Error Handling

### Error Types

```rust
#[derive(Debug, thiserror::Error)]
pub enum TrackerError {
    #[error("Log file not found: {0}")]
    LogNotFound(PathBuf),
    
    #[error("Failed to parse log line: {0}")]
    ParseError(String),
    
    #[error("API request failed: {0}")]
    ApiError(#[from] reqwest::Error),
    
    
    #[error("Configuration error: {0}")]
    ConfigError(String),
}

pub type Result<T> = std::result::Result<T, TrackerError>;
```

### Graceful Degradation

- API failures: Show cached data or "unavailable" message
- Log parsing errors: Skip malformed lines, log warning
- Config errors: Use defaults, warn user

## Testing Strategy

### Unit Tests

```rust
#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_parse_create_game_line() {
        let line = "D 12:00:00.000 GameState.DebugPrintPower() - CREATE_GAME";
        let result = parse_line(line);
        assert!(matches!(result, Some(LogEvent::CreateGame)));
    }
    
    #[test]
    fn test_entity_tag_update() {
        let mut entity = Entity::new(1);
        entity.set_tag(GameTag::Health, 5);
        assert_eq!(entity.get_tag(GameTag::Health), Some(5));
    }
}
```

### Integration Tests

```rust
#[tokio::test]
async fn test_full_game_parsing() {
    let log_content = include_str!("../test_data/sample_game.log");
    let parser = LogParser::new();
    
    let events: Vec<_> = parser.parse_all(log_content).collect();
    
    assert!(events.iter().any(|e| matches!(e, LogEvent::GameStart(_))));
    assert!(events.iter().any(|e| matches!(e, LogEvent::GameEnd(_))));
}
```

## Performance Considerations

1. **Log Parsing**: Use compiled regex patterns, process lines incrementally
2. **Entity Storage**: HashMap with pre-allocated capacity
3. **UI Updates**: Batch updates, use GTK's idle handlers
4. **API Calls**: Cache responses, implement rate limiting
5. **Memory**: Stream large files, avoid unnecessary allocations
