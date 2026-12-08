# Hearthstone Log Parsing Analysis

This document provides a comprehensive analysis of how Hearthstone Deck Tracker (HDT) parses Hearthstone log files, with specific focus on Battlegrounds-relevant events.

## Table of Contents

1. [Overview](#overview)
2. [Log Configuration](#log-configuration)
3. [Log File Types](#log-file-types)
4. [Log Line Format](#log-line-format)
5. [Parsing Pipeline](#parsing-pipeline)
6. [Key Regex Patterns](#key-regex-patterns)
7. [Entity and Tag System](#entity-and-tag-system)
8. [Block System](#block-system)
9. [Battlegrounds-Specific Events](#battlegrounds-specific-events)
10. [Implementation Recommendations](#implementation-recommendations)

---

## Overview

Hearthstone writes game events to log files in real-time. HDT monitors these files and parses them to reconstruct game state. The parsing system consists of:

- **File watchers** that monitor log files for new content
- **Line parsers** that extract timestamps and content
- **Handlers** that interpret specific event types
- **State managers** that maintain game context

---

## Log Configuration

### Location

Hearthstone reads its logging configuration from:
```
%LOCALAPPDATA%\Blizzard\Hearthstone\log.config
```

On Linux (via Wine/Proton):
```
~/.local/share/Steam/steamapps/compatdata/[appid]/pfx/drive_c/users/steamuser/Local Settings/Application Data/Blizzard/Hearthstone/log.config
```

### Required Configuration

HDT requires the following log modules to be enabled:

| Module | Purpose | Verbose |
|--------|---------|---------|
| `Power` | Main game events (entities, tags, blocks) | **Yes** |
| `LoadingScreen` | Game mode transitions | No |
| `Arena` | Arena drafting | No |
| `Achievements` | Achievement events | No |

### Example log.config

```ini
[Power]
LogLevel=1
FilePrinting=true
ConsolePrinting=false
ScreenPrinting=false
Verbose=true

[LoadingScreen]
LogLevel=1
FilePrinting=true
ConsolePrinting=false
ScreenPrinting=false
Verbose=false

[Arena]
LogLevel=1
FilePrinting=true
ConsolePrinting=false
ScreenPrinting=false
Verbose=false

[Achievements]
LogLevel=1
FilePrinting=true
ConsolePrinting=false
ScreenPrinting=false
Verbose=false
```

**Important**: `Verbose=true` is required for `Power` to get full entity details.

---

## Log File Types

### Power.log

The primary log file containing all game events. Located at:
```
[HearthstoneDir]/Logs/Power.log
```

HDT filters Power.log for specific prefixes:
- `PowerTaskList.DebugPrintPower` - Main game events
- `GameState.DebugPrintPower` - Alternative game state output
- `GameState.SendChoices` - Player choices
- `GameState.DebugPrintChoices` - Choice debug info
- `GameState.DebugPrintEntitiesChosen` - Selected entities
- `GameState.DebugPrintEntityChoices` - Entity choice options
- `GameState.DebugPrintOptions` - Available options
- `PowerProcessor.EndCurrentTaskList` - Task list completion markers

### LoadingScreen.log

Contains game mode transitions:
```
LoadingScreen.OnSceneLoaded() - prevMode=HUB currMode=BACON
```

Key scene modes for Battlegrounds:
- `BACON` - Battlegrounds lobby/game
- `HUB` - Main menu
- `GAMEPLAY` - Standard game modes

### Arena.log

Arena draft information (less relevant for BG tracker).

### Achievements.log

Achievement-related events.

---

## Log Line Format

### Basic Structure

```
<Level> <Timestamp> <Content>
```

Where:
- `Level` - Single character: `D` (Debug), `W` (Warning), `E` (Error)
- `Timestamp` - Format: `HH:mm:ss.fffffff` (7 decimal places)
- `Content` - The actual log message

### Examples

```
D 14:23:45.1234567 PowerTaskList.DebugPrintPower() - BLOCK_START BlockType=TRIGGER Entity=[...
D 14:23:45.1234568 PowerTaskList.DebugPrintPower() -     TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_ACTION
```

### Timestamp Regex

```csharp
Regex(@"^(?<level>[DIWE]) (?<ts>[\d:.]+) (?<line>.*)$")
```

---

## Parsing Pipeline

### Architecture Overview

```
                                    +------------------+
                                    | LogConfigUpdater |
                                    +--------+---------+
                                             |
                                             v
+----------+    +-----------------+    +-----------+
| Log File |--->| LogFileWatcher  |--->| LogReader |
+----------+    +-----------------+    +-----+-----+
                                             |
                                             v
                                    +------------------+
                                    | LogWatcherManager|
                                    +--------+---------+
                                             |
              +------------------------------+------------------------------+
              |                              |                              |
              v                              v                              v
      +---------------+            +-----------------+            +------------------+
      | PowerHandler  |            |LoadingScreenHdlr|            | ChoicesHandler   |
      +-------+-------+            +--------+--------+            +--------+---------+
              |                              |                              |
              v                              v                              v
      +---------------+            +-----------------+            +------------------+
      |TagChangeHandler|           | Mode Detection  |            | Choice Processing|
      +-------+-------+            +-----------------+            +------------------+
              |
              v
      +------------------+
      | TagChangeActions |
      +--------+---------+
              |
              v
      +---------------+
      | HsGameState   |
      +---------------+
```

### Key Classes

#### LogFileWatcher (`HearthWatcher/LogReader/LogFileWatcher.cs`)

Low-level file monitoring with:
- 100ms polling interval
- 100,000 line buffer limit
- Automatic file rotation detection
- UTF-8 encoding support

```csharp
public class LogFileWatcher
{
    private const int MaxFileLength = 100000;  // Buffer limit
    
    public List<LogLine> Collect();  // Returns new lines since last call
}
```

#### LogLine (`HearthWatcher/LogReader/LogLine.cs`)

Parses individual log lines:

```csharp
public class LogLine
{
    public DateTime Time { get; }      // Parsed timestamp
    public string LineContent { get; } // Raw line content
    public string Line { get; }        // Content after prefix stripping
}
```

#### LogWatcherManager (`Hearthstone Deck Tracker/LogReader/LogWatcherManager.cs`)

Orchestrates all log handlers. Initializes watchers with specific filters:

```csharp
_powerWatcher = new LogWatcher(new LogWatcherInfo 
{
    Name = "Power",
    StartsWithFilters = new[] 
    {
        "PowerTaskList.DebugPrintPower",
        "GameState.DebugPrintPower",
        // ... other filters
    },
    ContainsFilters = new[] { "Begin Spectating" }
});
```

#### PowerHandler (`Hearthstone Deck Tracker/LogReader/Handlers/PowerHandler.cs`)

Main parser (~1400 lines) that handles:
- Entity creation (`FULL_ENTITY`, `SHOW_ENTITY`)
- Tag changes (`TAG_CHANGE`)
- Block events (`BLOCK_START`, `BLOCK_END`)
- Game/Player entity creation

#### TagChangeActions (`Hearthstone Deck Tracker/LogReader/Handlers/TagChangeActions.cs`)

Implements all tag change logic (~1380 lines):
- Player state changes
- Card zone transitions
- Battlegrounds-specific events
- Game phase transitions

#### HsGameState (`Hearthstone Deck Tracker/LogReader/HsGameState.cs`)

Maintains current game state:
- Current block stack
- Entity dictionary
- Player information
- Game metadata

---

## Key Regex Patterns

From `LogConstants.cs`:

### Entity Patterns

```csharp
// Game entity
Regex(@"GameEntity EntityID=(?<id>(\d+))")

// Player entity  
Regex(@"Player EntityID=(?<id>(\d+)) PlayerID=(?<playerId>(\d+)) GameAccountId=(?<gameAccountId>(.+))")

// Full entity creation
Regex(@"FULL_ENTITY - Updating.*id=(?<id>(\d+)).*zone=(?<zone>(\w+)).*CardID=(?<cardId>(\w*))")

// Show entity (revealing hidden card)
Regex(@"SHOW_ENTITY - Updating Entity=(?<entity>(.+)) CardID=(?<cardId>(\w*))")

// Entity reference (inline)
Regex(@"\[.*id=(?<id>(\d+)).*zone=(?<zone>(\w+)).*zonePos=(?<zonePos>(\d+)).*cardId=(?<cardId>(\w*)).*player=(?<player>(\d+)).*type=(?<type>(\w+))\]")
```

### Tag Patterns

```csharp
// Tag change
Regex(@"TAG_CHANGE Entity=(?<entity>(.+)) tag=(?<tag>(\w+)) value=(?<value>(\w+))")

// Tag on creation
Regex(@"tag=(?<tag>(\w+)) value=(?<value>(\w+))")

// Tag (numeric)
Regex(@"tag=(?<tag>(\d+)) value=(?<value>(\w+))")
```

### Block Patterns

```csharp
// Block start (complex)
Regex(@"BLOCK_START BlockType=(?<type>(\w+)) Entity=(?<entity>(.+)) EffectCardId=(?<effectCardId>(.*)) EffectIndex=(?<effectIndex>(.+)) Target=(?<target>(.*))")

// Alternative block start format
Regex(@"BLOCK_START SubOption=(?<subOption>(.*)) TriggerKeyword=(?<triggerKeyword>(.*)) BlockType=(?<type>(\w+)) Entity=(?<entity>(.+)) EffectCardId=(?<effectCardId>(.*)) EffectIndex=(?<effectIndex>(.+)) Target=(?<target>(.*))")

// Block end
Regex(@"BLOCK_END")
```

### Game State Patterns

```csharp
// Create game
Regex(@"CREATE_GAME")

// Player entity in create game
Regex(@"PlayerID=(?<id>(\d+)), PlayerName=(?<name>(.+))")
```

---

## Entity and Tag System

### Entity Types

Entities represent all game objects:

| Entity Type | Description |
|-------------|-------------|
| `GameEntity` | The game itself (ID=1) |
| `Player` | Player entities |
| `Card` | Minions, spells, heroes |

### Key Game Tags

Tags are key-value pairs attached to entities:

#### General Tags

| Tag | Description |
|-----|-------------|
| `ZONE` | Current zone (HAND, PLAY, DECK, GRAVEYARD, etc.) |
| `ZONE_POSITION` | Position within zone |
| `CONTROLLER` | Owning player ID |
| `CARDTYPE` | MINION, SPELL, HERO, HERO_POWER, etc. |
| `STEP` | Current game step |
| `TURN` | Current turn number |

#### Battlegrounds Tags

| Tag | Description |
|-----|-------------|
| `PLAYER_TECH_LEVEL` | Tavern tier (1-6) |
| `PLAYER_TRIPLES` | Triple count |
| `BACON_DUMMY_PLAYER` | Marks Bob (the bartender) |
| `NEXT_OPPONENT_PLAYER_ID` | Next combat opponent |
| Tag 2022 | BG setup phase flag |
| Tag 3533 | BG combat setup (Duos) |

### Zone Types

| Zone | Description |
|------|-------------|
| `DECK` | Cards in deck |
| `HAND` | Cards in hand |
| `PLAY` | Cards on board |
| `GRAVEYARD` | Destroyed cards |
| `SETASIDE` | Temporarily removed |
| `SECRET` | Secret cards |

---

## Block System

Blocks represent nested game actions. They're essential for understanding cause-effect relationships.

### Block Types

| Type | Description |
|------|-------------|
| `TRIGGER` | Triggered effect |
| `POWER` | Card power activation |
| `ATTACK` | Attack action |
| `PLAY` | Card played |
| `DEATHS` | Death processing |
| `FATIGUE` | Fatigue damage |

### Block Structure

Blocks can be nested:

```
BLOCK_START BlockType=PLAY Entity=[player] ...
    TAG_CHANGE Entity=[card] tag=ZONE value=PLAY
    BLOCK_START BlockType=POWER Entity=[card] ...
        BLOCK_START BlockType=TRIGGER Entity=[triggered] ...
            TAG_CHANGE Entity=[target] tag=DAMAGE value=3
        BLOCK_END
    BLOCK_END
BLOCK_END
```

### Block Class (HsGameState.cs)

```csharp
public class Block
{
    public string Type { get; }
    public int? Id { get; }
    public string? CardId { get; }
    public int? PlayerId { get; }
    public bool? HasTarget { get; }
    public int? Target { get; }
    public Block? Parent { get; }
    public List<int> CreatedEntityIds { get; }
    
    public bool IsSpellBlock { get; }
    public bool HasSpellSchool(int entityId, SpellSchool school) { ... }
}
```

---

## Battlegrounds-Specific Events

### Game Mode Detection

From `LoadingScreen.log`:
```
LoadingScreen.OnSceneLoaded() - prevMode=HUB currMode=BACON
```

In code:
```csharp
if(currMode == Mode.BACON)
{
    // Entering Battlegrounds
}
```

### Hero Selection Phase

Detected via `BACON_HERO_CAN_BE_DRAFTED` tag or choice presentation:
```
D 14:23:45.000 GameState.DebugPrintEntityChoices() - id=1 Player=Player ChoiceType=GENERAL
D 14:23:45.001 GameState.DebugPrintEntityChoices() -   Source=
D 14:23:45.002 GameState.DebugPrintEntityChoices() -   Entities[0]=[entityName=... id=X zone=SETASIDE ...]
```

### Tavern Tier Changes

```
TAG_CHANGE Entity=[PlayerEntity] tag=PLAYER_TECH_LEVEL value=2
```

In TagChangeActions.cs:
```csharp
case (int)GameTag.PLAYER_TECH_LEVEL:
    // Tavern tier upgraded
    break;
```

### Triple Detection

```
TAG_CHANGE Entity=[PlayerEntity] tag=PLAYER_TRIPLES value=1
```

### Shop vs Combat Phase

Detected via Tag 2022 (setup state):
```csharp
// In TagChangeActions.cs
private void OnBattlegroundsSetupChange(int id)
{
    // value changes between shop and combat phases
}
```

### Combat Opponent

```
TAG_CHANGE Entity=[PlayerEntity] tag=NEXT_OPPONENT_PLAYER_ID value=3
```

### Bob Detection

```
TAG_CHANGE Entity=[Entity] tag=BACON_DUMMY_PLAYER value=1
```

### Minion Buy/Sell

Buy detected via zone transition from Bob's board to player's hand:
```
TAG_CHANGE Entity=[Minion] tag=ZONE value=HAND
TAG_CHANGE Entity=[Minion] tag=CONTROLLER value=[PlayerId]
```

Sell detected via zone transition to SETASIDE:
```
TAG_CHANGE Entity=[Minion] tag=ZONE value=SETASIDE
```

### Special BG Items

#### Marin's Treasures
```
TAG_CHANGE Entity=[...] tag=BACON_IS_MAGIC_ITEM_DISCOVER value=1
```

#### Trinkets (Souvenir Stand)
```
TAG_CHANGE Entity=[...] tag=BACON_TRINKET value=1
```

### Combat Results

Combat results can be inferred from:
1. Health changes to hero entities
2. Final damage calculations
3. Placement after combat phase ends

---

## Implementation Recommendations

### For Rust Implementation

1. **Use async file watching** - Consider `notify` crate for file system events
2. **Compile regex once** - Use `lazy_static` or `once_cell` for regex patterns
3. **State machine for phases** - Clearly separate hero selection, shop, and combat phases
4. **Entity store** - Use `HashMap<u32, Entity>` for fast entity lookup
5. **Event system** - Emit typed events for each significant game action

### Minimal BG Event Set

For a focused BG tracker, monitor these events:

| Event | Detection Method |
|-------|------------------|
| Game Start | `currMode=BACON` in LoadingScreen |
| Hero Selection | Choice entities with hero cards |
| Phase Change | Tag 2022 changes |
| Tier Up | `PLAYER_TECH_LEVEL` tag |
| Triple | `PLAYER_TRIPLES` tag |
| Buy | Zone change PLAY->HAND with controller change |
| Sell | Zone change to SETASIDE |
| Combat Start | Tag 2022 to combat state |
| Combat End | Tag 2022 to shop state |
| Game End | `STEP=FINAL_GAMEOVER` or `PLAYSTATE=WON/LOST` |

### Parsing Priority

1. **Power.log** - Essential, must have
2. **LoadingScreen.log** - Important for mode detection
3. **Achievements.log** - Optional, for additional tracking
4. **Arena.log** - Not needed for BG

### Error Handling

- Handle log file rotation (file truncation)
- Handle missing/malformed lines gracefully
- Maintain partial state on parse errors
- Log warnings for unknown tags (game updates add new ones)

---

## References

- HDT Source: [HearthSim/Hearthstone-Deck-Tracker](https://github.com/HearthSim/Hearthstone-Deck-Tracker)
- Hearthstone Data: [HearthSim/hsdata](https://github.com/HearthSim/hsdata)
- Game Tags: [HearthSim/HearthDb](https://github.com/HearthSim/HearthDb)
