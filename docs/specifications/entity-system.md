# Entity System Specification

This document specifies the entity and tag system used in Hearthstone, with focus on Battlegrounds-relevant components.

## Overview

Hearthstone uses an entity-component system where:
- **Entities** are identified by unique integer IDs
- **Tags** are key-value pairs attached to entities
- **CardIDs** link entities to card definitions

## Entity Types

### Game Entity (ID 1)

Always the first entity created. Tracks global game state.

**Key Tags:**
| Tag | Description | Example Values |
|-----|-------------|----------------|
| `TURN` | Current turn number | 0, 1, 2, ... |
| `STATE` | Game state | RUNNING, COMPLETE |
| `STEP` | Current step | BEGIN_MULLIGAN, MAIN_START |
| `NEXT_STEP` | Next step | MAIN_READY |

### Player Entity

One per player (8 in Battlegrounds). Tracks player-level state.

**Key Tags:**
| Tag | Description | Example Values |
|-----|-------------|----------------|
| `CONTROLLER` | Player number | 1-8 |
| `PLAYER_ID` | Player identifier | 1-8 |
| `HERO_ENTITY` | Hero entity ID | 64 |
| `PLAYER_TECH_LEVEL` | Tavern tier | 1-6 |
| `PLAYER_LEADERBOARD_PLACE` | Final placement | 1-8 |
| `RESOURCES` | Current gold | 0-10+ |
| `RESOURCES_USED` | Gold spent this turn | 0-10+ |
| `MAXHANDSIZE` | Hand size limit | 10 |
| `TIMEOUT` | Turn timeout value | 75 |

### Hero Entity

The hero card for each player.

**Key Tags:**
| Tag | Description | Example Values |
|-----|-------------|----------------|
| `ZONE` | Current zone | PLAY |
| `CARDTYPE` | Entity type | HERO |
| `HEALTH` | Base health | 40 |
| `DAMAGE` | Damage taken | 0-40 |
| `ARMOR` | Armor amount | 0-99 |
| `CONTROLLER` | Owning player | 1-8 |
| `ATK` | Attack (some heroes) | 0-99 |

**Effective Health Calculation:**
```
effective_health = HEALTH - DAMAGE + ARMOR
```

### Hero Power Entity

The hero power associated with each hero.

**Key Tags:**
| Tag | Description | Example Values |
|-----|-------------|----------------|
| `ZONE` | Current zone | PLAY |
| `CARDTYPE` | Entity type | HERO_POWER |
| `CREATOR` | Creating hero ID | 64 |
| `EXHAUSTED` | Used this turn | 0, 1 |
| `CONTROLLER` | Owning player | 1-8 |

### Minion Entity

Creatures on the board or in hand.

**Key Tags:**
| Tag | Description | Example Values |
|-----|-------------|----------------|
| `ZONE` | Current zone | HAND, PLAY, GRAVEYARD |
| `ZONE_POSITION` | Position in zone | 1-7 |
| `CARDTYPE` | Entity type | MINION |
| `ATK` | Attack value | 0-999 |
| `HEALTH` | Health value | 1-999 |
| `DAMAGE` | Damage taken | 0-998 |
| `CONTROLLER` | Owning player | 1-8 |
| `EXHAUSTED` | Attacked this turn | 0, 1 |
| `NUM_TURNS_IN_PLAY` | Turns on board | 0-99 |

**Keyword Tags:**
| Tag | Description | Values |
|-----|-------------|--------|
| `TAUNT` | Has taunt | 0, 1 |
| `DIVINE_SHIELD` | Has divine shield | 0, 1 |
| `POISONOUS` | Has poisonous | 0, 1 |
| `VENOMOUS` | Has venomous (same as poisonous) | 0, 1 |
| `REBORN` | Has reborn | 0, 1 |
| `WINDFURY` | Attack count | 0, 1, 2 (mega) |
| `STEALTH` | Has stealth | 0, 1 |
| `CANT_BE_TARGETED_BY_SPELLS` | Elusive | 0, 1 |
| `DEATHRATTLE` | Has deathrattle | 0, 1 |
| `BATTLECRY` | Has battlecry | 0, 1 |

**Battlegrounds-Specific Tags:**
| Tag | Description | Values |
|-----|-------------|--------|
| `BACON_TRIPLED` | Is golden | 0, 1 |
| `BACON_MINION_IS_LEVEL_TWO` | Alternative golden | 0, 1 |
| `PREMIUM` | Golden visual | 0, 1 |

### Spell Entity

Spells (rare in BG, but quests/trinkets).

**Key Tags:**
| Tag | Description | Example Values |
|-----|-------------|----------------|
| `ZONE` | Current zone | HAND, PLAY |
| `CARDTYPE` | Entity type | SPELL |
| `CONTROLLER` | Owning player | 1-8 |

### Quest Entity (BG)

Quest cards in Battlegrounds.

**Key Tags:**
| Tag | Description | Values |
|-----|-------------|--------|
| `ZONE` | Current zone | PLAY, HAND |
| `CARDTYPE` | Entity type | SPELL |
| `QUEST_PROGRESS` | Progress toward goal | 0-N |
| `QUEST_PROGRESS_TOTAL` | Goal amount | N |
| `SIDEQUEST` | Is quest type | 1 |

### Trinket Entity (BG)

Trinket cards (lesser/greater).

**Key Tags:**
| Tag | Description | Values |
|-----|-------------|--------|
| `ZONE` | Current zone | PLAY, HAND |
| `CARDTYPE` | Entity type | SPELL |
| `BACON_IS_LESSER_TRINKET` | Is lesser trinket | 0, 1 |
| `BACON_IS_GREATER_TRINKET` | Is greater trinket | 0, 1 |

## Zone System

### Zone Types

| Zone | Value | Description |
|------|-------|-------------|
| `INVALID` | 0 | Unknown/error |
| `PLAY` | 1 | On board |
| `DECK` | 2 | In deck/pool |
| `HAND` | 3 | In hand |
| `GRAVEYARD` | 4 | Dead/sold |
| `REMOVEDFROMGAME` | 5 | Completely removed |
| `SETASIDE` | 6 | Set aside (temporary) |
| `SECRET` | 7 | Secret zone |

### Zone Position

Position within a zone (1-indexed):
- **Board:** 1 = leftmost, 7 = rightmost
- **Hand:** 1 = leftmost, 10 = rightmost

```
Board positions:
[1] [2] [3] [4] [5] [6] [7]
```

## Game Tags Reference

### Core Tags (Numeric IDs)

These are the actual numeric values used in the log:

```rust
pub enum GameTag {
    // Zone and position
    Zone = 49,
    ZonePosition = 50,
    Controller = 51,
    
    // Card properties
    CardType = 202,
    Cost = 48,
    Atk = 47,
    Health = 45,
    Damage = 44,
    Durability = 187,  // Weapons
    Armor = 292,
    
    // States
    Exhausted = 393,
    Frozen = 260,
    Silenced = 188,
    
    // Keywords
    Taunt = 190,
    DivineShield = 194,
    Windfury = 189,
    Charge = 197,
    Stealth = 191,
    Poisonous = 363,
    Lifesteal = 685,
    Reborn = 2129,
    
    // Battlegrounds specific
    PlayerTechLevel = 2029,
    PlayerLeaderboardPlace = 2056,
    BaconTripled = 2427,
    BaconMinionIsLevelTwo = 2528,
    
    // Game state
    Turn = 20,
    Step = 19,
    NextStep = 198,
    State = 17,
    PlayState = 17,
    
    // Quest/Progress
    QuestProgress = 534,
    QuestProgressTotal = 535,
    
    // Resources
    Resources = 1038,
    ResourcesUsed = 1039,
    TempResources = 1040,
    
    // Misc
    NumTurnsInPlay = 1256,
    Creator = 191,
    Premium = 402,
}
```

### Tag Value Enums

**Zone Values:**
```rust
pub enum Zone {
    Invalid = 0,
    Play = 1,
    Deck = 2,
    Hand = 3,
    Graveyard = 4,
    RemovedFromGame = 5,
    SetAside = 6,
    Secret = 7,
}
```

**CardType Values:**
```rust
pub enum CardType {
    Invalid = 0,
    Game = 1,
    Player = 2,
    Hero = 3,
    Minion = 4,
    Spell = 5,
    Enchantment = 6,
    Weapon = 7,
    Item = 8,
    Token = 9,
    HeroPower = 10,
    Blank = 11,
    GameModeButton = 12,
    MoveMinion = 22,
    Battleground = 23,
    BaconQuest = 25,
}
```

**Step Values:**
```rust
pub enum Step {
    Invalid = 0,
    BeginFirst = 1,
    BeginShuffle = 2,
    BeginDraw = 3,
    BeginMulligan = 4,
    MainBegin = 5,
    MainReady = 6,
    MainResource = 7,
    MainDraw = 8,
    MainStart = 9,
    MainAction = 10,
    MainCombat = 11,
    MainEnd = 12,
    MainNext = 13,
    FinalWrapup = 14,
    FinalGameover = 15,
    MainCleanup = 16,
    MainStartTriggers = 17,
}
```

**PlayState Values:**
```rust
pub enum PlayState {
    Invalid = 0,
    Playing = 1,
    Winning = 2,
    Losing = 3,
    Won = 4,
    Lost = 5,
    Tied = 6,
    Disconnected = 7,
    Conceded = 8,
}
```

## Entity Representation

### Rust Entity Struct

```rust
use std::collections::HashMap;

/// Unique entity identifier
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EntityId(pub i32);

/// Card definition identifier
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CardId(pub String);

/// A game entity with tags
#[derive(Debug, Clone)]
pub struct Entity {
    /// Unique ID assigned by game
    pub id: EntityId,
    
    /// Card ID (e.g., "BGS_038")
    pub card_id: Option<CardId>,
    
    /// Entity name (from log, may be localized)
    pub name: Option<String>,
    
    /// Tag storage
    tags: HashMap<GameTag, i32>,
}

impl Entity {
    pub fn new(id: EntityId) -> Self {
        Self {
            id,
            card_id: None,
            name: None,
            tags: HashMap::new(),
        }
    }
    
    /// Set a tag value
    pub fn set_tag(&mut self, tag: GameTag, value: i32) {
        self.tags.insert(tag, value);
    }
    
    /// Get a tag value
    pub fn get_tag(&self, tag: GameTag) -> Option<i32> {
        self.tags.get(&tag).copied()
    }
    
    /// Get tag with default
    pub fn get_tag_or(&self, tag: GameTag, default: i32) -> i32 {
        self.get_tag(tag).unwrap_or(default)
    }
    
    /// Check if entity is in a specific zone
    pub fn in_zone(&self, zone: Zone) -> bool {
        self.get_tag(GameTag::Zone) == Some(zone as i32)
    }
    
    /// Get entity's zone
    pub fn zone(&self) -> Zone {
        self.get_tag(GameTag::Zone)
            .map(Zone::from)
            .unwrap_or(Zone::Invalid)
    }
    
    /// Get entity's zone position
    pub fn zone_position(&self) -> i32 {
        self.get_tag_or(GameTag::ZonePosition, 0)
    }
    
    /// Get controller (player number)
    pub fn controller(&self) -> i32 {
        self.get_tag_or(GameTag::Controller, 0)
    }
    
    /// Check if this is a minion
    pub fn is_minion(&self) -> bool {
        self.get_tag(GameTag::CardType) == Some(CardType::Minion as i32)
    }
    
    /// Check if this is a hero
    pub fn is_hero(&self) -> bool {
        self.get_tag(GameTag::CardType) == Some(CardType::Hero as i32)
    }
    
    /// Get attack value
    pub fn attack(&self) -> i32 {
        self.get_tag_or(GameTag::Atk, 0)
    }
    
    /// Get health value
    pub fn health(&self) -> i32 {
        self.get_tag_or(GameTag::Health, 0)
    }
    
    /// Get current damage
    pub fn damage(&self) -> i32 {
        self.get_tag_or(GameTag::Damage, 0)
    }
    
    /// Get effective health (health - damage)
    pub fn effective_health(&self) -> i32 {
        self.health() - self.damage()
    }
    
    /// Check if entity has taunt
    pub fn has_taunt(&self) -> bool {
        self.get_tag_or(GameTag::Taunt, 0) > 0
    }
    
    /// Check if entity has divine shield
    pub fn has_divine_shield(&self) -> bool {
        self.get_tag_or(GameTag::DivineShield, 0) > 0
    }
    
    /// Check if entity has poisonous
    pub fn has_poisonous(&self) -> bool {
        self.get_tag_or(GameTag::Poisonous, 0) > 0
    }
    
    /// Check if entity has reborn
    pub fn has_reborn(&self) -> bool {
        self.get_tag_or(GameTag::Reborn, 0) > 0
    }
    
    /// Check if entity is golden (tripled)
    pub fn is_golden(&self) -> bool {
        self.get_tag_or(GameTag::BaconTripled, 0) > 0 ||
        self.get_tag_or(GameTag::BaconMinionIsLevelTwo, 0) > 0 ||
        self.get_tag_or(GameTag::Premium, 0) > 0
    }
    
    /// Get windfury attacks
    pub fn windfury(&self) -> i32 {
        self.get_tag_or(GameTag::Windfury, 0)
    }
}
```

### Entity Manager

```rust
use std::collections::HashMap;

pub struct EntityManager {
    entities: HashMap<EntityId, Entity>,
    game_entity: Option<EntityId>,
    players: Vec<EntityId>,
}

impl EntityManager {
    pub fn new() -> Self {
        Self {
            entities: HashMap::with_capacity(256),
            game_entity: None,
            players: Vec::with_capacity(8),
        }
    }
    
    /// Create a new entity
    pub fn create(&mut self, id: EntityId) -> &mut Entity {
        self.entities.entry(id).or_insert_with(|| Entity::new(id))
    }
    
    /// Get entity by ID
    pub fn get(&self, id: EntityId) -> Option<&Entity> {
        self.entities.get(&id)
    }
    
    /// Get mutable entity by ID
    pub fn get_mut(&mut self, id: EntityId) -> Option<&mut Entity> {
        self.entities.get_mut(&id)
    }
    
    /// Set the game entity
    pub fn set_game_entity(&mut self, id: EntityId) {
        self.game_entity = Some(id);
    }
    
    /// Get the game entity
    pub fn game_entity(&self) -> Option<&Entity> {
        self.game_entity.and_then(|id| self.get(id))
    }
    
    /// Add a player entity
    pub fn add_player(&mut self, id: EntityId) {
        self.players.push(id);
    }
    
    /// Get all entities in a zone
    pub fn in_zone(&self, zone: Zone) -> impl Iterator<Item = &Entity> {
        self.entities.values().filter(move |e| e.in_zone(zone))
    }
    
    /// Get entities controlled by player in zone
    pub fn player_zone(&self, player: i32, zone: Zone) -> Vec<&Entity> {
        self.entities
            .values()
            .filter(|e| e.controller() == player && e.in_zone(zone))
            .collect()
    }
    
    /// Get player's board (minions in play zone, sorted by position)
    pub fn player_board(&self, player: i32) -> Vec<&Entity> {
        let mut board: Vec<_> = self.entities
            .values()
            .filter(|e| {
                e.controller() == player &&
                e.in_zone(Zone::Play) &&
                e.is_minion()
            })
            .collect();
        board.sort_by_key(|e| e.zone_position());
        board
    }
    
    /// Clear all entities (new game)
    pub fn clear(&mut self) {
        self.entities.clear();
        self.game_entity = None;
        self.players.clear();
    }
    
    /// Get current turn number
    pub fn current_turn(&self) -> i32 {
        self.game_entity()
            .and_then(|e| e.get_tag(GameTag::Turn))
            .unwrap_or(0)
    }
}
```

## Battlegrounds-Specific Entities

### Hero Detection

```rust
/// Check if card_id is a BG hero
pub fn is_bg_hero(card_id: &str) -> bool {
    card_id.starts_with("TB_BaconShop_Hero_") ||
    card_id.starts_with("BG_Hero_")
}

/// Check if card_id is a BG hero power
pub fn is_bg_hero_power(card_id: &str) -> bool {
    card_id.starts_with("TB_BaconShop_HP_") ||
    card_id.starts_with("BG_HP_")
}
```

### Minion Tier Detection

```rust
/// BG minion tiers are determined by card database, not tags
/// The PLAYER_TECH_LEVEL tag is for the player's tavern tier
pub struct CardDatabase {
    minion_tiers: HashMap<String, i32>,
}

impl CardDatabase {
    pub fn get_minion_tier(&self, card_id: &str) -> Option<i32> {
        self.minion_tiers.get(card_id).copied()
    }
}
```

### Combat State Extraction

```rust
/// Extract combat state from entity manager
pub fn extract_combat_state(
    manager: &EntityManager,
    local_player: i32,
    opponent_player: i32,
) -> CombatState {
    let player_board = manager.player_board(local_player);
    let opponent_board = manager.player_board(opponent_player);
    
    CombatState {
        player_minions: player_board.iter().map(|e| MinionState::from(*e)).collect(),
        opponent_minions: opponent_board.iter().map(|e| MinionState::from(*e)).collect(),
    }
}

#[derive(Debug, Clone)]
pub struct MinionState {
    pub card_id: String,
    pub attack: i32,
    pub health: i32,
    pub taunt: bool,
    pub divine_shield: bool,
    pub poisonous: bool,
    pub reborn: bool,
    pub windfury: i32,
    pub golden: bool,
}

impl From<&Entity> for MinionState {
    fn from(entity: &Entity) -> Self {
        Self {
            card_id: entity.card_id.as_ref().map(|c| c.0.clone()).unwrap_or_default(),
            attack: entity.attack(),
            health: entity.effective_health(),
            taunt: entity.has_taunt(),
            divine_shield: entity.has_divine_shield(),
            poisonous: entity.has_poisonous(),
            reborn: entity.has_reborn(),
            windfury: entity.windfury(),
            golden: entity.is_golden(),
        }
    }
}
```

## See Also

- [Log Format Specification](log-format.md) - Power.log format
- [Components - Entity System](../architecture/components.md#2-entity-system-coreentities)
- [HDT Overview](../analysis/hdt-overview.md) - Original implementation
