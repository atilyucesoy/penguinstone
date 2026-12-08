# Hearthstone Deck Tracker (HDT) - Architecture Overview

This document provides a comprehensive analysis of the Hearthstone Deck Tracker codebase, focusing on architecture, key components, data flow, and Battlegrounds-specific implementation details.

## Project Information

| Property | Value |
|----------|-------|
| Framework | .NET Framework 4.7.2 |
| UI Framework | WPF (Windows Presentation Foundation) |
| Platform | Windows x86 (32-bit) |
| Version | 1.49.4 |
| Company | HearthSim |

## Solution Structure

The solution contains 8 projects:

| Project | Purpose |
|---------|---------|
| **Hearthstone Deck Tracker** | Main WPF application |
| **HearthWatcher** | Standalone library for game state watching via log parsing |
| **HearthWatcher.Test** | Unit tests for HearthWatcher |
| **HDTTests** | Unit tests for main application |
| **HDTUpdate** | Auto-update functionality |
| **HDTUninstaller** | Uninstaller utility |
| **Bootstrap** | Application bootstrapper |
| **SignToolShim** | Code signing utility |

## Main Project Structure

```
Hearthstone Deck Tracker/
├── API/                    # Plugin API
├── BobsBuddy/              # Combat simulation integration
├── Commands/               # WPF commands
├── Controls/               # UI controls (including overlays)
│   └── Overlay/
│       ├── Battlegrounds/  # BG-specific overlays (15+ subdirs)
│       ├── Constructed/    # Constructed mode overlays
│       └── Arena/          # Arena overlays
├── Enums/                  # Enumerations
├── FlyoutControls/         # Settings flyout panels
├── Hearthstone/            # Core game logic
│   ├── Arena/              # Arena-specific logic
│   ├── CounterSystem/      # Counter overlays
│   ├── EffectSystem/       # Active effects tracking
│   ├── Entities/           # Entity model
│   ├── RelatedCardsSystem/ # Related cards feature
│   └── Secrets/            # Secret tracking
├── HsReplay/               # HSReplay.net integration
├── Images/                 # Static images and themes
├── Importing/              # Deck importing
├── Live/                   # Live streaming features
├── LogReader/              # Log file parsing
│   ├── Handlers/           # Log line handlers
│   └── Interfaces/         # Handler interfaces
├── Plugins/                # Plugin system
├── Replay/                 # Replay generation
├── Stats/                  # Statistics tracking
├── Utility/                # Utility classes
│   ├── Analytics/          # Analytics/telemetry
│   ├── Assets/             # Asset management
│   ├── Battlegrounds/      # BG utilities
│   └── ...
└── Windows/                # WPF windows
```

## Key Components

### 1. Core.cs - Application Entry Point

The static `Core` class serves as the application's central coordinator:

```csharp
public static class Core
{
    public static GameV2 Game { get; }           // Central game state
    public static MainWindow MainWindow { get; } // Main settings window
    public static OverlayWindow Overlay { get; } // Transparent overlay
    private static readonly LogWatcherManager LogWatcherManger;
}
```

**Responsibilities:**
- Application initialization and configuration
- Managing the overlay update loop (16ms intervals)
- Coordinating between game state, log watcher, and UI
- HearthMirror initialization (memory reading via IPC)
- Handling game running/stopped events

### 2. GameV2.cs - Central Game State

The `GameV2` class holds all current game state:

```csharp
public class GameV2 : IGame
{
    public Player Player { get; }
    public Player Opponent { get; }
    public Dictionary<int, Entity> Entities { get; }
    public GameMode CurrentGameMode { get; }
    public Mode CurrentMode { get; }
    public SecretsManager SecretsManager { get; }
    public BattlegroundsSessionViewModel BattlegroundsSessionViewModel { get; }
    public CounterManager CounterManager { get; }
    // ... many more properties
}
```

**Key Properties for BG:**
- `IsBattlegroundsMatch` - Whether current game is BG
- `BattlegroundsBoardState` - Current board snapshot
- `BattlegroundsHeroLatestTavernUpTurn` - Turn tracking per hero
- `BattlegroundsHeroTriplesByTier` - Triple tracking per hero

### 3. LogWatcherManager.cs - Log Parsing Orchestration

Coordinates all log file watching:

```csharp
public class LogWatcherManager
{
    // Log handlers
    private readonly PowerHandler _powerLineHandler;
    private readonly GameInfoHandler _gameInfoHandler;
    private readonly ChoicesHandler _choicesHandler;
    private readonly ArenaHandler _arenaHandler;
    private readonly LoadingScreenHandler _loadingScreenHandler;
    
    // Watched log files
    public static LogWatcherInfo AchievementsLogWatcherInfo;
    public static LogWatcherInfo PowerLogWatcherInfo;      // Main game state
    public static LogWatcherInfo ArenaLogWatcherInfo;
    public static LogWatcherInfo LoadingScreenLogWatcherInfo;
}
```

**Log Processing Flow:**
1. `LogWatcher` (from HearthWatcher) monitors log directory
2. New lines are filtered based on `StartsWithFilters` and `ContainsFilters`
3. Lines are dispatched to appropriate handlers based on namespace
4. Handlers update `HsGameState` and trigger `GameEventHandler` callbacks

### 4. GameEventHandler.cs - Event Processing (~2400 lines)

Implements `IGameHandler` interface, handles all game events:

**Key Event Methods:**
```csharp
public class GameEventHandler : IGameHandler
{
    // Lifecycle
    void HandleInMenu();
    void HandleGameStart(DateTime timestamp);
    void HandleGameEnd(bool stateComplete);
    
    // Turn events
    void TurnStart(ActivePlayer player, int turnNumber);
    void HandleTurnsInPlayChange(Entity entity, int turn);
    
    // Card events
    void HandlePlayerDraw(Entity entity, string cardId, int turn);
    void HandleOpponentDraw(int turn);
    void HandlePlayerPlay(Entity entity, string cardId, int turn);
    void HandleOpponentPlay(Entity entity, string cardId, int turn);
    
    // BG-specific
    void HandleBattlegroundsPlayerTechLevel(int turn, int techLevel);
    void HandleBattlegroundsOpponentTechLevel(string odPlayerId, int odTechLevel);
    void HandleMergedCard();
    void HandleBattlegroundsCombatStart();
}
```

### 5. Watchers.cs - Memory Reading Coordination

Static class that manages ~20 watchers using HearthMirror providers:

```csharp
public static class Watchers
{
    // Key watchers
    public static ArenaWatcher ArenaWatcher;
    public static BaconWatcher BaconWatcher;           // BG mode
    public static DeckPickerWatcher DeckPickerWatcher;
    public static ExperienceWatcher ExperienceWatcher;
    public static QueueWatcher QueueWatcher;
    public static SceneWatcher SceneWatcher;
    public static BattlegroundsLeaderboardWatcher BattlegroundsLeaderboardWatcher;
    public static OpponentBoardStateWatcher OpponentBoardStateWatcher;
    // ... more watchers
}
```

**Watcher Pattern:**
- Each watcher polls HearthMirror at intervals
- Watchers fire events when state changes
- Events trigger UI updates or game state changes

## Data Flow Architecture

```
┌─────────────────────────────────────────────────────────────────────────┐
│                              HEARTHSTONE                                 │
│                    (Writes to log files in Logs/ dir)                   │
└─────────────────────────────────────────────────────────────────────────┘
                                    │
                                    ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                       HearthWatcher.LogWatcher                          │
│              (Monitors Power.log, LoadingScreen.log, etc.)              │
└─────────────────────────────────────────────────────────────────────────┘
                                    │
                                    ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                          LogWatcherManager                              │
│    ┌──────────────┬───────────────┬───────────────┬──────────────┐     │
│    │ PowerHandler │ChoicesHandler │LoadingScreen  │ ArenaHandler │     │
│    │              │               │   Handler     │              │     │
│    └──────────────┴───────────────┴───────────────┴──────────────┘     │
└─────────────────────────────────────────────────────────────────────────┘
                                    │
                                    ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                             HsGameState                                 │
│           (Intermediate state, tracks block context, etc.)              │
└─────────────────────────────────────────────────────────────────────────┘
                                    │
                                    ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                          GameEventHandler                               │
│                    (Implements IGameHandler interface)                  │
│        ┌────────────────────────────────────────────────────┐          │
│        │  HandleGameStart, HandleGameEnd, TurnStart,        │          │
│        │  HandlePlayerDraw, HandleBattlegroundsCombatStart  │          │
│        └────────────────────────────────────────────────────┘          │
└─────────────────────────────────────────────────────────────────────────┘
                                    │
                    ┌───────────────┼───────────────┐
                    ▼               ▼               ▼
             ┌──────────┐   ┌──────────┐   ┌──────────────┐
             │  GameV2  │   │  Stats   │   │  HSReplay    │
             │ (State)  │   │ Tracking │   │   Upload     │
             └──────────┘   └──────────┘   └──────────────┘
                    │
                    ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                        Core.UpdateOverlay()                             │
│                          (16ms loop)                                    │
└─────────────────────────────────────────────────────────────────────────┘
                                    │
                                    ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                          OverlayWindow                                  │
│                    (WPF transparent window)                             │
│         ┌─────────────────────────────────────────────────┐            │
│         │  BattlegroundsHeroPicking, BobsBuddyPanel,      │            │
│         │  SessionRecap, MinionBrowser, TierTriples...    │            │
│         └─────────────────────────────────────────────────┘            │
└─────────────────────────────────────────────────────────────────────────┘

                    PARALLEL DATA SOURCE (HearthMirror)
                    
┌─────────────────────────────────────────────────────────────────────────┐
│                              HEARTHSTONE                                 │
│                       (Process memory via IPC)                          │
└─────────────────────────────────────────────────────────────────────────┘
                                    │
                                    ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                          HearthMirror.dll                               │
│              (IPC client - spawns separate process)                     │
└─────────────────────────────────────────────────────────────────────────┘
                                    │
                                    ▼
┌─────────────────────────────────────────────────────────────────────────┐
│                             Watchers                                    │
│    ┌────────────────┬────────────────┬────────────────────────────┐    │
│    │ SceneWatcher   │ BaconWatcher   │ BattlegroundsLeaderboard   │    │
│    │                │                │        Watcher             │    │
│    └────────────────┴────────────────┴────────────────────────────┘    │
└─────────────────────────────────────────────────────────────────────────┘
                                    │
                                    ▼
                            OverlayWindow
```

## Dependencies

### NuGet Packages

| Package | Version | Purpose |
|---------|---------|---------|
| MahApps.Metro | 1.6.5 | WPF Metro-style UI framework |
| LiveCharts | 0.9.7 | Charts for statistics |
| Newtonsoft.Json | 12.0.3 | JSON serialization |
| Squirrel.Windows | 1.9.1 | Auto-update framework |
| WPFLocalizeExtension | 3.5.0 | Localization support |
| HtmlAgilityPack | 1.11.23 | HTML parsing for imports |
| SharpRaven | 2.4.0 | Sentry error reporting |

### HearthSim Libraries (lib/)

| Library | Purpose |
|---------|---------|
| **HearthDb.dll** | Card database - provides `Card` objects, card IDs, localized names, mechanics |
| **HearthMirror.dll** | Memory reading via IPC - reads game state directly from Hearthstone process |
| **HSReplay.dll** | HSReplay.net API client - replay uploads, stats fetching, OAuth |
| **BobsBuddy.dll** | Combat simulation - predicts BG combat outcomes |
| **De.TorstenMandelkow.MetroChart.dll** | Additional charting components |

## Battlegrounds-Specific Architecture

### BG Overlay Components

Located in `Controls/Overlay/Battlegrounds/`:

| Directory | Components |
|-----------|------------|
| **HeroPicking/** | `BattlegroundsHeroPicking.xaml`, `BattlegroundsHeroPickingViewModel`, `BattlegroundsSingleHeroStats` |
| **Session/** | `BattlegroundsSession.xaml`, session recap UI |
| **Minions/** | Minion browser, tier filters, type filters |
| **Composition/** | Comp stats overlay, board analysis |
| **Guides/** | Hero guides, quest guides, trinket guides |
| **QuestPicking/** | Quest selection helper |
| **TrinketPicking/** | Trinket selection helper |
| **MinionPinning/** | Pin minions for reference |
| **Tier7/** | Premium feature overlays |
| **Inspiration/** | Build inspiration feature |

### BG-Specific Classes

```csharp
// State tracking
BattlegroundsBoardState          // Current board state
BattlegroundsDuosBoardState      // Duos mode board state  
BattlegroundsHeroPickState       // Hero selection state
BattlegroundsTrinketPickState    // Trinket selection state

// Database
BattlegroundsDb                  // BG minion/hero data

// Utilities
BattlegroundsUtils               // Helper methods
```

### BG Event Flow

1. **Hero Picking:** `BaconWatcher` detects hero choices via HearthMirror
2. **Game Start:** `LoadingScreenHandler` detects BG game start
3. **Turn Updates:** `PowerHandler` parses entity changes
4. **Combat Phase:** `GameEventHandler.HandleBattlegroundsCombatStart()` triggers Bob's Buddy
5. **Combat Simulation:** `BobsBuddy.BobsBuddyInvoker` runs simulation
6. **Results Display:** `BobsBuddyPanel` shows win/loss percentages

### Bob's Buddy Integration

Located in `BobsBuddy/`:

```csharp
public class BobsBuddyInvoker
{
    // Creates simulation input from game state
    public async Task<BobsBuddyOutput> Run();
    
    // Updates UI with results
    private void ShowResult(BobsBuddyOutput output);
}
```

The simulation runs on a separate thread and displays:
- Win probability
- Tie probability  
- Loss probability
- Lethal chances
- Expected damage ranges

## Architecture Patterns

### 1. Event-Driven Architecture
- Log parsing triggers events through `IGameHandler`
- Watchers fire events on state changes
- UI subscribes to state changes

### 2. MVVM Pattern
- ViewModels for complex overlay components
- Example: `BattlegroundsHeroPickingViewModel`
- Data binding between ViewModels and XAML

### 3. Singleton Pattern
- `Core` static class
- `Config.Instance`
- `DeckList.Instance`

### 4. Observer Pattern
- Watchers observe game memory
- GameEventHandler observes log parser
- Overlay observes game state

### 5. Strategy Pattern
- Different handlers for different log namespaces
- Different secret managers per game mode

## Key Files Reference

| File | Lines | Purpose |
|------|-------|---------|
| `Core.cs` | ~500 | App initialization, overlay loop |
| `GameEventHandler.cs` | ~2400 | All game event handling |
| `GameV2.cs` | ~700 | Central game state |
| `Watchers.cs` | ~500 | Memory reading coordination |
| `LogWatcherManager.cs` | ~190 | Log parsing orchestration |
| `Config.cs` | ~1000 | Configuration management |
| `OverlayWindow.xaml.cs` | ~1500 | Overlay UI logic |

## Linux Port Considerations

### Cannot Be Ported Directly
1. **HearthMirror** - Windows-specific memory reading
2. **WPF** - Windows-only UI framework
3. **Win32 APIs** - Window positioning, process detection

### Can Be Reused/Referenced
1. **Log parsing logic** - Platform-independent text parsing
2. **Combat simulation** - BobsBuddy is math/logic only
3. **Entity/game state model** - Pure data structures
4. **HSReplay API integration** - HTTP-based, platform-independent

### Must Be Reimplemented
1. **Overlay system** - GTK4 + gtk4-layer-shell for Wayland
2. **Memory reading** - Not possible on Linux, log-only approach
3. **Process detection** - Linux /proc filesystem
4. **Configuration storage** - XDG directories

## Next Steps

See related documents:
- [Battlegrounds Features](battlegrounds-features.md) - Detailed BG feature analysis
- [Log Parsing](log-parsing.md) - Power.log format and parsing
- [Bob's Buddy](bobs-buddy.md) - Combat simulation details
