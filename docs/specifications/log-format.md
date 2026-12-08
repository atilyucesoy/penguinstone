# Power.log Format Specification

This document specifies the format of Hearthstone's Power.log file as relevant to Battlegrounds tracking.

## Overview

Power.log is a plain text file containing game events. It is located at:
- **Windows:** `%LOCALAPPDATA%\Blizzard\Hearthstone\Logs\Power.log`
- **Linux (Wine/Proton):** `~/.steam/steam/steamapps/compatdata/<appid>/pfx/drive_c/users/steamuser/Local Settings/Application Data/Blizzard/Hearthstone/Logs/Power.log`

The file is overwritten each time Hearthstone starts.

## Line Format

Each line follows this general structure:

```
D HH:MM:SS.NNNNNNN LoggerName.MethodName() - Content
```

### Components

| Component | Description | Example |
|-----------|-------------|---------|
| `D` | Log level (Debug) | `D` |
| `HH:MM:SS.NNNNNNN` | Timestamp (local time) | `12:34:56.7890123` |
| `LoggerName` | Source component | `GameState`, `PowerTaskList` |
| `MethodName()` | Method that logged | `DebugPrintPower()` |
| `Content` | Log content | `CREATE_GAME` |

### Example Lines

```
D 12:34:56.7890123 GameState.DebugPrintPower() - CREATE_GAME
D 12:34:56.7890124 GameState.DebugPrintPower() -     GameEntity EntityID=1
D 12:34:56.7890125 GameState.DebugPrintPower() -         tag=TURN value=0
```

## Logger Types

### GameState.DebugPrintPower()

Primary logger for game state changes. Most important for tracking.

### PowerTaskList.DebugPrintPower()

Task-based view of the same events. Often duplicates GameState but with different timing.

### PowerProcessor.PrepareHistoryForCurrentTaskList()

Lower-level processing events. Less useful for tracking.

## Event Types

### CREATE_GAME

Marks the start of a new game.

```
D 12:34:56.0000000 GameState.DebugPrintPower() - CREATE_GAME
D 12:34:56.0000001 GameState.DebugPrintPower() -     GameEntity EntityID=1
D 12:34:56.0000002 GameState.DebugPrintPower() -         tag=TURN value=0
D 12:34:56.0000003 GameState.DebugPrintPower() -         tag=STATE value=RUNNING
D 12:34:56.0000004 GameState.DebugPrintPower() -         tag=NEXT_STEP value=BEGIN_MULLIGAN
```

**Regex Pattern:**
```rust
r"CREATE_GAME"
```

### Player Entity

Created immediately after CREATE_GAME for each player.

```
D 12:34:56.0000010 GameState.DebugPrintPower() -     Player EntityID=2 PlayerID=1 GameAccountId=[hi=144115198130930503 lo=12345678]
D 12:34:56.0000011 GameState.DebugPrintPower() -         tag=CONTROLLER value=1
D 12:34:56.0000012 GameState.DebugPrintPower() -         tag=PLAYER_ID value=1
D 12:34:56.0000013 GameState.DebugPrintPower() -         tag=HERO_ENTITY value=0
```

**Regex Pattern:**
```rust
r"Player EntityID=(\d+) PlayerID=(\d+) GameAccountId=\[hi=(\d+) lo=(\d+)\]"
```

### FULL_ENTITY

Creates a new entity with initial tags.

```
D 12:34:56.0000100 GameState.DebugPrintPower() - FULL_ENTITY - Creating ID=64 CardID=TB_BaconShop_Hero_01
D 12:34:56.0000101 GameState.DebugPrintPower() -     tag=ZONE value=PLAY
D 12:34:56.0000102 GameState.DebugPrintPower() -     tag=CARDTYPE value=HERO
D 12:34:56.0000103 GameState.DebugPrintPower() -     tag=HEALTH value=40
D 12:34:56.0000104 GameState.DebugPrintPower() -     tag=CONTROLLER value=1
```

**Regex Patterns:**
```rust
// First line
r"FULL_ENTITY - Creating ID=(\d+) CardID=(\S*)"

// Indented tags (within FULL_ENTITY block)
r"^\s+tag=(\w+) value=(-?\d+)"
```

### SHOW_ENTITY

Reveals a previously hidden entity's card ID.

```
D 12:34:56.0000200 GameState.DebugPrintPower() - SHOW_ENTITY - Updating Entity=[entityName=UNKNOWN ENTITY [cardType=INVALID] id=123 zone=DECK zonePos=0 cardId= player=1] CardID=BGS_038
D 12:34:56.0000201 GameState.DebugPrintPower() -     tag=ZONE value=HAND
D 12:34:56.0000202 GameState.DebugPrintPower() -     tag=ZONE_POSITION value=3
```

**Regex Pattern:**
```rust
r"SHOW_ENTITY - Updating Entity=\[.*?id=(\d+).*?\] CardID=(\S*)"
```

### TAG_CHANGE

Updates an existing entity's tag.

```
D 12:34:56.0000300 GameState.DebugPrintPower() - TAG_CHANGE Entity=[entityName=Sneed id=456 zone=PLAY zonePos=3 cardId=BGS_111 player=1] tag=ATK value=8
D 12:34:56.0000301 GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=TURN value=5
D 12:34:56.0000302 GameState.DebugPrintPower() - TAG_CHANGE Entity=[entityName=Bob's Tavern id=64 zone=PLAY zonePos=0 cardId=TB_BaconShop_Hero_01 player=1] tag=PLAYER_LEADERBOARD_PLACE value=4
```

**Regex Patterns:**
```rust
// Entity with name
r"TAG_CHANGE Entity=\[entityName=([^\]]*) id=(\d+).*?\] tag=(\w+) value=(-?\d+)"

// GameEntity
r"TAG_CHANGE Entity=GameEntity tag=(\w+) value=(-?\d+)"

// Player entity
r"TAG_CHANGE Entity=(\w+) tag=(\w+) value=(-?\d+)"
```

### HIDE_ENTITY

Hides an entity (moves to hidden zone).

```
D 12:34:56.0000400 GameState.DebugPrintPower() - HIDE_ENTITY - Entity=[entityName=Alleycat id=789 zone=PLAY zonePos=1 cardId=CFM_315 player=1] tag=ZONE value=REMOVEDFROMGAME
```

**Regex Pattern:**
```rust
r"HIDE_ENTITY - Entity=\[.*?id=(\d+).*?\] tag=ZONE value=(\w+)"
```

### BLOCK_START / BLOCK_END

Groups related events into a block.

```
D 12:34:56.0000500 GameState.DebugPrintPower() - BLOCK_START BlockType=TRIGGER Entity=[entityName=Sneed id=456 zone=PLAY zonePos=3 cardId=BGS_111 player=1] EffectCardId= EffectIndex=0 Target=0 SubOption=-1
D 12:34:56.0000501 GameState.DebugPrintPower() -     TAG_CHANGE ...
D 12:34:56.0000502 GameState.DebugPrintPower() -     FULL_ENTITY ...
D 12:34:56.0000503 GameState.DebugPrintPower() - BLOCK_END
```

**Block Types:**
- `TRIGGER` - Triggered ability
- `POWER` - Hero power activation
- `PLAY` - Card played
- `ATTACK` - Attack initiated
- `DEATHS` - Death processing
- `RITUAL` - Start of combat effects

**Regex Patterns:**
```rust
r"BLOCK_START BlockType=(\w+) Entity=\[.*?id=(\d+).*?\]"
r"BLOCK_END"
```

### META_DATA

Additional metadata within blocks.

```
D 12:34:56.0000600 GameState.DebugPrintPower() - META_DATA - Meta=TARGET Data=0 InfoCount=1
D 12:34:56.0000601 GameState.DebugPrintPower() -     Info[0] = [entityName=Alleycat id=789 zone=PLAY zonePos=1 cardId=CFM_315 player=1]
```

**Regex Pattern:**
```rust
r"META_DATA - Meta=(\w+) Data=(\d+) InfoCount=(\d+)"
```

## Battlegrounds-Specific Patterns

### Game Mode Detection

Battlegrounds is detected by the presence of specific hero cards:

```
FULL_ENTITY - Creating ID=64 CardID=TB_BaconShop_Hero_XX
```

CardID prefix `TB_BaconShop_Hero_` indicates Battlegrounds.

### Phase Detection

**Hero Selection Start:**
```
TAG_CHANGE Entity=GameEntity tag=STEP value=BEGIN_MULLIGAN
TAG_CHANGE Entity=GameEntity tag=NEXT_STEP value=MAIN_READY
```

Plus hero choices shown as FULL_ENTITY with `CardID=TB_BaconShop_Hero_*`

**Recruit Phase Start:**
```
TAG_CHANGE Entity=GameEntity tag=STEP value=MAIN_START
```

**Combat Phase Start:**
```
BLOCK_START BlockType=TRIGGER ... [combat-related entity]
```

Combined with detecting opponent's revealed board.

**Game Over:**
```
TAG_CHANGE Entity=[player] tag=PLAYER_LEADERBOARD_PLACE value=X
TAG_CHANGE Entity=GameEntity tag=STATE value=COMPLETE
```

### Tavern Tier Changes

```
TAG_CHANGE Entity=[player] tag=PLAYER_TECH_LEVEL value=2
```

### Health Changes

```
TAG_CHANGE Entity=[player_hero] tag=DAMAGE value=15
```

Health = Base Health - Damage + Armor

### Turn Counter

```
TAG_CHANGE Entity=GameEntity tag=TURN value=5
```

Note: BG turns are doubled (recruit + combat count separately).

### Minion Zone Changes

```
TAG_CHANGE Entity=[minion] tag=ZONE value=PLAY
TAG_CHANGE Entity=[minion] tag=ZONE_POSITION value=3
```

Zone values:
- `DECK` - In deck (shop pool)
- `HAND` - In hand
- `PLAY` - On board
- `GRAVEYARD` - Dead/sold
- `REMOVEDFROMGAME` - Completely removed

## Parsing Considerations

### Multi-line Entities

FULL_ENTITY and SHOW_ENTITY span multiple lines. Parser must track state:

```rust
enum ParserState {
    Normal,
    InFullEntity { id: i32, card_id: String, tags: Vec<(Tag, i32)> },
    InShowEntity { id: i32, card_id: String, tags: Vec<(Tag, i32)> },
    InBlock { block_type: String, depth: u32 },
}
```

### Indentation

Indentation indicates hierarchy but is not strictly consistent. Use regex that handles variable whitespace:

```rust
r"^\s*tag=(\w+) value=(-?\d+)"
```

### Entity References

Entities can be referenced in multiple ways:
1. `GameEntity` - The game entity (ID 1)
2. `[entityName=X id=Y ...]` - Full entity reference
3. `EntityName` - Player name directly

### Timestamp Parsing

Timestamps are local time, 7 decimal places:

```rust
// Format: HH:MM:SS.NNNNNNN
let pattern = r"^D (\d{2}):(\d{2}):(\d{2})\.(\d{7})";
```

### Log Rotation

Hearthstone overwrites Power.log on startup. Watch for:
1. File truncation (position > file size)
2. File deletion and recreation

## Sample Log Snippets

### Battlegrounds Game Start

```
D 12:00:00.0000000 GameState.DebugPrintPower() - CREATE_GAME
D 12:00:00.0000001 GameState.DebugPrintPower() -     GameEntity EntityID=1
D 12:00:00.0000002 GameState.DebugPrintPower() -         tag=TURN value=0
D 12:00:00.0000003 GameState.DebugPrintPower() -         tag=STATE value=RUNNING
D 12:00:00.0000010 GameState.DebugPrintPower() -     Player EntityID=2 PlayerID=1 GameAccountId=[hi=144115198130930503 lo=12345]
D 12:00:00.0000011 GameState.DebugPrintPower() -         tag=CONTROLLER value=1
D 12:00:00.0000050 GameState.DebugPrintPower() - FULL_ENTITY - Creating ID=64 CardID=TB_BaconShop_Hero_01
D 12:00:00.0000051 GameState.DebugPrintPower() -     tag=ZONE value=SETASIDE
D 12:00:00.0000052 GameState.DebugPrintPower() -     tag=CARDTYPE value=HERO
D 12:00:00.0000053 GameState.DebugPrintPower() -     tag=HEALTH value=40
```

### Hero Selection

```
D 12:00:01.0000000 GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=STEP value=BEGIN_MULLIGAN
D 12:00:01.0000100 GameState.DebugPrintPower() - FULL_ENTITY - Creating ID=70 CardID=TB_BaconShop_Hero_35
D 12:00:01.0000101 GameState.DebugPrintPower() -     tag=ZONE value=HAND
D 12:00:01.0000200 GameState.DebugPrintPower() - FULL_ENTITY - Creating ID=71 CardID=TB_BaconShop_Hero_12
D 12:00:01.0000201 GameState.DebugPrintPower() -     tag=ZONE value=HAND
D 12:00:01.0000300 GameState.DebugPrintPower() - FULL_ENTITY - Creating ID=72 CardID=TB_BaconShop_Hero_50
D 12:00:01.0000301 GameState.DebugPrintPower() -     tag=ZONE value=HAND
D 12:00:01.0000400 GameState.DebugPrintPower() - FULL_ENTITY - Creating ID=73 CardID=TB_BaconShop_Hero_22
D 12:00:01.0000401 GameState.DebugPrintPower() -     tag=ZONE value=HAND
```

### Minion Purchase

```
D 12:02:00.0000000 GameState.DebugPrintPower() - BLOCK_START BlockType=PLAY Entity=[entityName=Alleycat id=100 zone=HAND zonePos=1 cardId=CFM_315 player=1]
D 12:02:00.0000001 GameState.DebugPrintPower() -     TAG_CHANGE Entity=[entityName=Alleycat id=100 zone=HAND zonePos=1 cardId=CFM_315 player=1] tag=ZONE value=PLAY
D 12:02:00.0000002 GameState.DebugPrintPower() -     TAG_CHANGE Entity=[entityName=Alleycat id=100 zone=PLAY zonePos=1 cardId=CFM_315 player=1] tag=ZONE_POSITION value=1
D 12:02:00.0000003 GameState.DebugPrintPower() - BLOCK_END
```

### Combat Damage

```
D 12:05:00.0000000 GameState.DebugPrintPower() - TAG_CHANGE Entity=[entityName=Bob's Tavern id=64 zone=PLAY zonePos=0 cardId=TB_BaconShop_Hero_01 player=1] tag=DAMAGE value=8
D 12:05:00.0000001 GameState.DebugPrintPower() - TAG_CHANGE Entity=[entityName=Bob's Tavern id=64 zone=PLAY zonePos=0 cardId=TB_BaconShop_Hero_01 player=1] tag=PREDAMAGE value=0
```

### Game End

```
D 12:30:00.0000000 GameState.DebugPrintPower() - TAG_CHANGE Entity=[entityName=PlayerName id=2 zone=PLAY zonePos=0 cardId= player=1] tag=PLAYER_LEADERBOARD_PLACE value=3
D 12:30:00.0000001 GameState.DebugPrintPower() - TAG_CHANGE Entity=GameEntity tag=STATE value=COMPLETE
```

## See Also

- [Entity System](entity-system.md) - Entity and tag details
- [Log Parsing Analysis](../analysis/log-parsing.md) - HDT parsing approach
- [Components - LogParser](../architecture/components.md#1-log-parser-corelog_parser)
