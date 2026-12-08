# HDT File Map

This document maps key Hearthstone Deck Tracker (HDT) source files to their purpose, serving as a reference when implementing equivalent functionality.

## Repository Structure

HDT source: `Hearthstone-Deck-Tracker/` (C#/.NET)

```
Hearthstone-Deck-Tracker/
├── Hearthstone Deck Tracker/          # Main application
│   ├── BobsBuddy/                     # Combat simulator
│   ├── Controls/                      # WPF controls
│   ├── Hearthstone/                   # Core game logic
│   ├── LogReader/                     # Log parsing
│   ├── Windows/                       # WPF windows
│   └── Utility/                       # Utilities
└── HearthSim.*/                       # Shared libraries
```

## Log Parsing

### Core Parsing

| HDT File | Purpose | Linux Equivalent |
|----------|---------|------------------|
| `LogReader/LogReader.cs` | Main log reading loop | `services/log_watcher.rs` |
| `LogReader/LogFileWatcher.cs` | File change detection | `notify` crate |
| `LogReader/Handlers/PowerHandler.cs` | Power.log line handling | `core/log_parser/parser.rs` |
| `LogReader/LogConstants.cs` | Regex patterns | `core/log_parser/patterns.rs` |

### Key Patterns (from LogConstants.cs)

```csharp
// Reference patterns
public const string EntityRegex = @"(?=id=)id=(\d+)";
public const string TagRegex = @"tag=(\w+)\s+value=(\w+)";
public const string CardIdRegex = @"cardId=(\w+)?";
public const string ZonePosRegex = @"zonePos=(\d+)";
public const string PlayerRegex = @"player=(\d+)";

// Block patterns
public const string BlockStartRegex = @"BLOCK_START.*BlockType=(\w+)";
public const string BlockEndRegex = @"BLOCK_END";

// Entity patterns
public const string FullEntityRegex = @"FULL_ENTITY.*Creating.*ID=(\d+).*CardID=(\w*)";
public const string ShowEntityRegex = @"SHOW_ENTITY.*Updating.*id=(\d+).*CardID=(\w*)";
public const string TagChangeRegex = @"TAG_CHANGE.*Entity=(.+)\stag=(\w+)\svalue=(\w+)";
```

## Entity System

### Core Classes

| HDT File | Purpose | Linux Equivalent |
|----------|---------|------------------|
| `Hearthstone/Entities/Entity.cs` | Entity class | `core/entities/entity.rs` |
| `Hearthstone/Enums/GameTag.cs` | Tag enum | `core/entities/tags.rs` |
| `Hearthstone/Enums/Zone.cs` | Zone enum | `core/entities/tags.rs` |
| `Hearthstone/Enums/CardType.cs` | Card type enum | `core/entities/tags.rs` |
| `Hearthstone/Player.cs` | Player state | `core/entities/player.rs` |

### Key Entity Methods

```csharp
// Entity.cs - Reference implementation
public int GetTag(GameTag tag) => Tags.TryGetValue(tag, out var value) ? value : 0;
public bool HasTag(GameTag tag) => Tags.ContainsKey(tag);
public void SetTag(GameTag tag, int value) => Tags[tag] = value;

public int Zone => GetTag(GameTag.ZONE);
public int ZonePosition => GetTag(GameTag.ZONE_POSITION);
public int Controller => GetTag(GameTag.CONTROLLER);
public bool IsInPlay => Zone == (int)Enums.Zone.PLAY;
public bool IsMinion => GetTag(GameTag.CARDTYPE) == (int)CardType.MINION;
```

## Game State

### Core State Classes

| HDT File | Purpose | Linux Equivalent |
|----------|---------|------------------|
| `Hearthstone/GameV2.cs` | Game state container | `core/game/state.rs` |
| `Hearthstone/IGame.cs` | Game interface | `core/game/state.rs` |
| `Hearthstone/GameState.cs` | State management | `services/game_manager.rs` |

### State Properties

```csharp
// GameV2.cs - Key properties
public Player Player { get; }
public Player Opponent { get; }
public Entity GameEntity { get; }
public int Turn => GameEntity?.GetTag(GameTag.TURN) ?? 0;
public bool IsBattlegroundsMatch { get; }
public Step CurrentStep { get; }
```

## Battlegrounds Specific

### BG Core

| HDT File | Purpose | Linux Equivalent |
|----------|---------|------------------|
| `Hearthstone/BattlegroundsUtils.cs` | BG utilities | `core/game/battlegrounds.rs` |
| `Hearthstone/BattlegroundsDb.cs` | BG card database | `services/card_database.rs` |
| `Hearthstone/Battlegrounds/BattlegroundsSessionViewModel.cs` | Session tracking | `viewmodels/session.rs` |

### Key BG Methods

```csharp
// BattlegroundsUtils.cs
public static bool IsBattlegroundsEntity(Entity entity)
{
    return entity?.Card?.IsBaconCard ?? false;
}

public static int GetTavernTier(Entity player)
{
    return player?.GetTag(GameTag.PLAYER_TECH_LEVEL) ?? 0;
}

// NOTE: This requires memory reading - not portable!
public static Race[] GetAvailableRaces()
{
    // Memory reading implementation
}
```

## Bob's Buddy (Combat Simulation)

### Simulator Core

| HDT File | Purpose | Linux Equivalent |
|----------|---------|------------------|
| `BobsBuddy/BobsBuddyInvoker.cs` | Main invoker | `viewmodels/bobs_buddy.rs` |
| `BobsBuddy/BobsBuddyUtils.cs` | Utility functions | `core/simulation/utils.rs` |
| `BobsBuddy/Simulation*.dll` | Actual simulation | `core/simulation/simulator.rs` |

**Note:** The actual simulation logic is in closed-source DLLs. We must reimplement from scratch.

### Simulation Interface

```csharp
// BobsBuddyInvoker.cs - Interface reference
public class BobsBuddyInvoker
{
    public async Task<SimulationResult> RunSimulation(
        BoardState playerBoard,
        BoardState opponentBoard,
        int iterations = 10000);
        
    public SimulationResult LastResult { get; }
    public SimulationState State { get; }  // Ready, Running, Complete
}

public class SimulationResult
{
    public double WinRate { get; }
    public double TieRate { get; }
    public double LossRate { get; }
    public double AverageDamageDealt { get; }
    public double AverageDamageTaken { get; }
    public double LethalRate { get; }
}
```

## Overlay System

### Overlay Windows

| HDT File | Purpose | Linux Equivalent |
|----------|---------|------------------|
| `Windows/OverlayWindow.xaml.cs` | Main overlay | `ui/overlay/window.rs` |
| `Controls/Overlay/BattlegroundsSession.xaml.cs` | Session panel | `ui/overlay/panels/session.rs` |
| `Controls/Overlay/BattlegroundsHeroPanel.xaml.cs` | Hero picking | `ui/overlay/panels/hero_picking.rs` |
| `Controls/Overlay/BobsBuddyPanel.xaml.cs` | Combat sim | `ui/overlay/panels/bobs_buddy.rs` |

### Positioning

```csharp
// OverlayWindow.xaml.cs - Coordinate system reference
private void UpdateOverlayPosition()
{
    // Hearthstone uses 1600x1200 virtual coordinates
    var point = new Point(x / 1600.0 * Width, y / 1200.0 * Height);
}

// Panel positions stored in config
public Point BattlegroundsSessionPosition { get; set; }
public Point BattlegroundsHeroPanelPosition { get; set; }
```

## API Integration

### HSReplay API

| HDT File | Purpose | Linux Equivalent |
|----------|---------|------------------|
| `HsReplay/Api/HsReplayClient.cs` | API client | `services/api/hsreplay.rs` |
| `HsReplay/Api/Tier7/Tier7Client.cs` | Tier7 API | `services/api/tier7.rs` |
| `HsReplay/Api/OAuthClient.cs` | OAuth flow | `services/api/hsreplay.rs` |

### API Endpoints

```csharp
// Tier7Client.cs - Endpoint reference
private const string BaseUrl = "https://api.hsreplay.net/v1/battlegrounds/";

public async Task<HeroStats[]> GetHeroStats(
    int minMmr, 
    int maxMmr,
    Race[] availableRaces);
    
public async Task<QuestStats[]> GetQuestStats(
    string heroCardId,
    int turn);
    
public async Task<TrinketStats[]> GetTrinketStats(
    string heroCardId,
    TrinketSlot slot);
```

## Data Models

### Stats Models

| HDT File | Purpose | Linux Equivalent |
|----------|---------|------------------|
| `HsReplay/Data/HeroStats.cs` | Hero stats | `services/api/tier7.rs` |
| `HsReplay/Data/QuestStats.cs` | Quest stats | `services/api/tier7.rs` |
| `HsReplay/Data/TrinketStats.cs` | Trinket stats | `services/api/tier7.rs` |

```csharp
// HeroStats.cs - Data model reference
public class HeroStats
{
    public string HeroCardId { get; set; }
    public int Tier { get; set; }
    public double AvgPlacement { get; set; }
    public double PickRate { get; set; }
    public double Top4Rate { get; set; }
    public double WinRate { get; set; }
    public long GamesPlayed { get; set; }
}
```

## Configuration

### Settings

| HDT File | Purpose | Linux Equivalent |
|----------|---------|------------------|
| `Utility/Config.cs` | Configuration | `app/config.rs` |
| `Utility/ConfigWrapper.cs` | Config access | `app/config.rs` |

```csharp
// Config.cs - Key settings
public class Config
{
    public string HearthstoneDirectory { get; set; }
    public string Language { get; set; }
    
    // BG settings
    public bool BattlegroundsSessionRecap { get; set; }
    public bool BattlegroundsShowHeroStats { get; set; }
    public bool BobsBuddyEnabled { get; set; }
    
    // Overlay positions
    public Point OverlayPlayerPosition { get; set; }
    // ...
}
```

## HearthSim Libraries

### Shared Libraries

| Library | Purpose | Linux Equivalent |
|---------|---------|------------------|
| `HearthSim.Core` | Core types | `core/` |
| `HearthDb` | Card database | `services/card_database.rs` |
| `HearthMirror` | Memory reading | **NOT PORTABLE** |

**HearthMirror** is used for memory reading and **cannot be ported**. Features requiring it need alternative approaches.

## Files NOT to Port

These files use Windows-specific or non-portable features:

| File | Reason |
|------|--------|
| `HearthMirror/*` | Memory reading |
| `Utility/User32.cs` | Win32 API |
| `Controls/Overlay/BattlegroundsQuestPicking*` | Depends on HearthMirror for board detection |
| `BobsBuddy/SimulatorProxy.cs` | Loads .NET DLLs |

## Summary: Most Important Files

For initial implementation, focus on these HDT files:

1. **Log Parsing:**
   - `LogReader/Handlers/PowerHandler.cs`
   - `LogReader/LogConstants.cs`

2. **Entity System:**
   - `Hearthstone/Entities/Entity.cs`
   - `Hearthstone/Enums/GameTag.cs`

3. **Game State:**
   - `Hearthstone/GameV2.cs`
   - `Hearthstone/BattlegroundsUtils.cs`

4. **API:**
   - `HsReplay/Api/Tier7/Tier7Client.cs`

5. **UI Reference:**
   - `Windows/OverlayWindow.xaml.cs`
   - `Controls/Overlay/BattlegroundsHeroPanel.xaml.cs`

## See Also

- [HDT Overview](../analysis/hdt-overview.md) - HDT architecture analysis
- [Log Parsing Analysis](../analysis/log-parsing.md) - Detailed parsing analysis
- [Bob's Buddy Analysis](../analysis/bobs-buddy.md) - Combat simulation analysis
