# Bob's Buddy Combat Simulation Analysis

This document analyzes the Bob's Buddy combat simulation system in HDT, focusing on the interface contract and data flow needed for reimplementation.

## Overview

Bob's Buddy is a Monte Carlo combat simulation system for Hearthstone Battlegrounds. HDT uses a **closed-source DLL** (`BobsBuddy.dll`) for the actual simulation logic. The HDT codebase provides:
- Data extraction from game state
- Simulation invocation and threading
- Result display
- Error handling and telemetry

For our Linux port, we need to **reimplement the simulation logic** while following the same interface patterns.

## Integration Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                         Game Events                              │
│  (Combat start, shopping phase, turn changes, attacks)          │
└─────────────────────────────────────────────────────────────────┘
                                │
                                ▼
┌─────────────────────────────────────────────────────────────────┐
│                    BobsBuddyInvoker                              │
│  - Captures board state from game entities                       │
│  - Creates Input object with all combat data                     │
│  - Manages simulation lifecycle (start, cancel, retry)           │
│  - Handles threading and timeouts                                │
└─────────────────────────────────────────────────────────────────┘
                                │
                                ▼
┌─────────────────────────────────────────────────────────────────┐
│                    SimulationRunner                              │
│  - Runs Monte Carlo simulations (10,000 iterations)              │
│  - Multi-threaded execution (CPU cores / 2)                      │
│  - Returns aggregated results                                    │
└─────────────────────────────────────────────────────────────────┘
                                │
                                ▼
┌─────────────────────────────────────────────────────────────────┐
│                    BobsBuddyPanel (UI)                           │
│  - Displays win/tie/loss percentages                             │
│  - Shows lethal chances                                          │
│  - Displays damage ranges                                        │
└─────────────────────────────────────────────────────────────────┘
```

## Trigger Events

### State Machine

The simulation follows a state machine (`BobsBuddyState` enum):

```
Initial                    → Waiting for combat
    │
    ▼
WaitingForTeammates        → Duos: waiting for teammate boards
    │
    ▼
Combat                     → Simulating current combat
    │
    ├──► CombatPartial     → Duos: partial simulation
    │
    ▼
Shopping                   → Post-combat, showing results
    │
    ▼
GameOver                   → Final combat results
```

### Trigger Points

| Event | Handler Method | Action |
|-------|---------------|--------|
| Combat phase starts | `OnBattlegroundsSetupChange()` | Start simulation |
| Duos combat starts | `OnBattlegroundsCombatSetupChange()` | Start Duos simulation |
| Shopping phase starts | `GameEventHandler.TurnStart()` | Show final results |
| Game ends | `HandleGameEnd()` | Save results |
| Attack occurs | `OnProposedAttacker()` | Update Duos partial |
| Mid-combat changes | Various tag changes | Re-run simulation |

### Timing Delays

```rust
const STATE_CHANGE_DELAY: Duration = Duration::from_millis(500);  // Default
const LICH_KING_DELAY: Duration = Duration::from_millis(2000);    // Reborn Rites
const LEAPFROGGER_TIMEOUT: Duration = Duration::from_millis(5000); // Complex board
const COMPLEX_BOARD_TIMEOUT: Duration = Duration::from_millis(3000); // 6+ minions
const DEFAULT_TIMEOUT: Duration = Duration::from_millis(1500);     // Normal
```

## Input Data Structure

### Input Object

```rust
struct SimulationInput {
    player: Player,
    opponent: Player,
    
    // Optional for Duos
    player_teammate: Option<Player>,
    opponent_teammate: Option<Player>,
    
    // Global state
    available_races: Vec<Race>,
    damage_cap: Option<i32>,
    anomaly: Option<Anomaly>,
    turn: i32,
    is_duos: bool,
}
```

### Player Data

```rust
struct Player {
    // Hero state
    health: i32,              // Hero.Health + Hero.ARMOR
    damage_taken: i32,        // Hero.DAMAGE tag
    tier: i32,                // PLAYER_TECH_LEVEL tag
    
    // Board
    board: Vec<Minion>,       // Ordered left-to-right
    
    // Hand (for some effects)
    hand: Vec<CardEntity>,    // Minions, spells, blood gems
    
    // Special state
    secrets: Vec<i32>,        // Secret DBF IDs
    hero_powers: Vec<HeroPower>, // Up to 2, with activation state
    quests: Vec<Quest>,       // Quest progress and rewards
    trinkets: Vec<Trinket>,   // Battlegrounds trinkets
    objectives: Vec<Objective>, // Duos objectives
    
    // Counters (from enchantments/tags)
    eternal_knight_counter: i32,
    undead_attack_bonus: i32,
    beast_attack_bonus: i32,
    beast_health_bonus: i32,
    elemental_play_counter: i32,
    pirates_summon_counter: i32,
    beasts_summon_counter: i32,
    blood_gem_attack_buff: i32,
    blood_gem_health_buff: i32,
    friendly_minions_dead_last_combat: i32,
    battlecry_counter: i32,
}
```

### Minion Data

```rust
struct Minion {
    // Identity
    card_id: String,
    dbf_id: i32,
    game_id: i32,             // Links to HDT entity
    
    // Base stats
    base_attack: i32,
    base_health: i32,         // Health - Damage
    tier: i32,
    golden: bool,
    
    // Keywords
    taunt: bool,
    divine_shield: bool,
    poison: bool,
    venomous: bool,
    windfury: bool,
    mega_windfury: bool,
    stealth: bool,
    reborn: bool,
    cleave: bool,
    
    // Script data (for special effects)
    script_data_num_1: i32,
    script_data_num_2: i32,
    script_data_num_3: i32,
    
    // Attached effects
    enchantments: Vec<Enchantment>,
}
```

### Attached Enchantments

Special enchantments that modify combat behavior:

| Enchantment | Effect |
|-------------|--------|
| ReplicatingMenace | Adds Magnetic deathrattle |
| ReplicatingMenaceGolden | Golden version |
| LivingSpores | Adds plant deathrattle |
| Leapfrogger | Adds leapfrog deathrattle |
| WhirringProtector | Adds rally effect |
| Various hero powers | Teron, Floop, Tavish effects |

## Output Data Structure

```rust
struct SimulationOutput {
    // Probabilities (0.0 - 1.0)
    win_rate: f32,
    tie_rate: f32,
    loss_rate: f32,
    
    // Lethal chances
    player_lethal_rate: f32,    // Opponent dies
    opponent_lethal_rate: f32,  // Player dies
    
    // Metadata
    simulation_count: i32,      // Iterations completed
    exit_condition: ExitCondition,
    
    // Damage distribution
    damage_results: Vec<i32>,   // Positive = player wins
}

enum ExitCondition {
    Time,       // Timed out
    Iterations, // Completed all iterations
}
```

### Display Format

```rust
// Win/Tie/Loss: "{0:0.#%}" format
// e.g., "45.3%", "12.1%", "42.6%"

// Damage: "X-Y" format (80th percentile range)
// e.g., "8-12" damage dealt
```

## Threading Model

### Parallel Execution

```rust
// Thread count: CPU cores / 2
let thread_count = num_cpus::get() / 2;

// Simulation call
let output = simulation_runner
    .simulate_multi_threaded(
        input,
        iterations,      // 10,000 default
        thread_count,
        timeout,         // 1500-5000ms
    )
    .await;
```

### Re-run Logic

Mid-combat updates can trigger re-simulation:

```rust
async fn try_rerun(&mut self) -> Option<Output> {
    if self.rerun_count <= 10 {  // Max 10 re-runs
        self.rerun_count += 1;
        self.output = None;
        return self.run_simulation().await;
    }
    None
}
```

## Combat Simulation Logic

### Core Algorithm (Monte Carlo)

```rust
fn simulate_combat(input: &Input) -> CombatResult {
    let mut player_board = input.player.board.clone();
    let mut opponent_board = input.opponent.board.clone();
    
    // Determine first attacker (random if same count)
    let player_attacks_first = determine_first_attacker(&player_board, &opponent_board);
    
    loop {
        // Check for combat end
        if player_board.is_empty() || opponent_board.is_empty() {
            break;
        }
        
        // Process attack
        let (attacker_board, defender_board) = if current_attacker_is_player {
            (&mut player_board, &mut opponent_board)
        } else {
            (&mut opponent_board, &mut player_board)
        };
        
        // Get next attacker
        let attacker = get_next_attacker(attacker_board);
        
        // Get defender (random, or adjacent for cleave)
        let defenders = get_defenders(defender_board, attacker.cleave);
        
        // Resolve attack
        resolve_attack(attacker, defenders);
        
        // Process triggers (deathrattles, on-damage, etc.)
        process_triggers();
        
        // Remove dead minions
        remove_dead_minions(&mut player_board);
        remove_dead_minions(&mut opponent_board);
        
        // Switch attacker
        current_attacker_is_player = !current_attacker_is_player;
    }
    
    calculate_result(player_board, opponent_board, input)
}
```

### Key Combat Mechanics

1. **Attack Order:** Minions attack left-to-right, alternating between players
2. **First Attacker:** Player with more minions attacks first; tie = random
3. **Target Selection:** Random defender (unless taunt exists)
4. **Cleave:** Attacks adjacent minions as well
5. **Divine Shield:** Absorbs first damage
6. **Poison/Venomous:** Kills on any damage
7. **Reborn:** Respawns with 1 health
8. **Deathrattles:** Trigger on death (ordered by play order)
9. **Damage Calculation:** Winner's remaining attack totals as damage

### Trigger Types

| Trigger | When |
|---------|------|
| Start of Combat | Before first attack |
| After Attack | After an attack resolves |
| On Damage | When minion takes damage |
| On Kill | When minion kills another |
| On Death | When minion dies |
| Deathrattle | After death, before removal |
| Avenge | After X friendly deaths |
| Reborn | After dying, before deathrattle |

## Error Handling

### Error States

```rust
enum BobsBuddyErrorState {
    None,                   // No error
    UpdateRequired,         // Version mismatch
    NotEnoughData,          // < 500 simulations
    UnknownCards,           // Card not in database
    UnsupportedCards,       // Known but not implemented
    UnsupportedInteraction, // Runtime error
}
```

### Validation

```rust
fn verify_card_supported(card: &Card) -> SupportedResult {
    if !card_database.contains(card.id) {
        return SupportedResult::UnknownCard;
    }
    if !implementations.contains(card.id) {
        return SupportedResult::UnsupportedCard;
    }
    SupportedResult::Supported
}
```

## Implementation Recommendations

### Phase 1: Basic Simulator

1. **Core combat loop** without special effects
2. **Basic keywords:** Taunt, Divine Shield, Poison, Windfury, Cleave
3. **Simple deathrattles:** Summon tokens
4. **Basic stats tracking**

### Phase 2: Extended Simulator

1. **Reborn mechanic**
2. **Complex deathrattles:** Buff effects, conditional summons
3. **Start of combat triggers**
4. **Avenge mechanics**

### Phase 3: Full Simulator

1. **All hero powers**
2. **All trinkets**
3. **All anomalies**
4. **Quest effects**
5. **Duos support**

### Data Sources Needed

1. **Card database:** All BG minions with abilities
2. **Hero power database:** All BG hero powers
3. **Trinket database:** All trinket effects
4. **Anomaly database:** All anomaly effects

### Testing Strategy

1. **Unit tests:** Individual mechanics
2. **Integration tests:** Full combat scenarios
3. **Regression tests:** Known HDT results
4. **Fuzzing:** Random board configurations

## Key Files Reference

| File | Purpose |
|------|---------|
| `BobsBuddy/BobsBuddyInvoker.cs` | Main integration class |
| `BobsBuddy/BobsBuddyState.cs` | State machine |
| `BobsBuddy/BobsBuddyUtils.cs` | Utility functions |
| `BobsBuddy/BobsBuddyPanel.cs` | UI display |

## Available Races Detection

**Critical Issue:** `BattlegroundsUtils.GetAvailableRaces()` requires memory reading.

### Workarounds for Linux:

1. **Manual selection:** User picks available races at game start
2. **Inference:** Detect from offered minions in shop (limited accuracy)
3. **Default to all:** Simulate with all races (less accurate)
4. **API lookup:** If HSReplay provides lobby race data (check API)

This is the main blocker for full Bob's Buddy accuracy on Linux without memory reading.
