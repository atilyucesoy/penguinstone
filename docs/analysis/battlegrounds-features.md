# Battlegrounds Features in HDT

This document catalogs all Battlegrounds-specific features in Hearthstone Deck Tracker, including their data sources and Linux portability status.

## Feature Summary Table

| # | Feature | Data Source | Tier7 Required | Linux Portable |
|---|---------|-------------|----------------|----------------|
| 1 | Hero Picking Stats | API | Yes | Yes |
| 2 | Quest Picking Stats | API | Yes | Yes |
| 3 | Trinket Picking Stats | API | Yes | Yes |
| 4 | Bob's Buddy Combat Sim | Log + Simulation | No | Yes — shipped (Firestone simulator) |
| 5 | Minions Browser | Local DB | No | Yes |
| 6 | Session Recap | Memory/Local/API | Partial | Partial |
| 7 | Opponent Board History | Log | No | Yes — shipped (log-based) |
| 8 | Turn Counter | Log | No | Yes |
| 9 | Tier 7 Pre-Lobby | API | N/A | Yes |
| 10 | Composition Guides | API | Premium | Yes |
| 11 | Hero Guides | API | No | Yes |
| 12 | Tavern Markers | Memory | Yes | No |
| 13 | Inspiration | API | Yes | Yes |
| 14 | Hero Panel Toast | Log | No | Yes |
| 15 | Anomaly Guides | API/Local | No | Yes |
| 16 | Quest Guides | API | No | Yes |
| 17 | Trinket Guides | API | No | Yes |
| 18 | Composition Stats | API | Yes | Yes |
| 19 | Dead Tracking | Log | No | Yes |
| 20 | Duos Support | Memory/Log | No | Partial |

---

## 1. Hero Picking Stats Overlay

**What it does:** Displays win rate statistics, average placement, and placement distribution for each hero during the hero selection phase. Shows tier ratings (S, A, B, C, D) and helps players make informed hero picks.

**When shown:** During the hero picking phase (mulligan) at the start of a Battlegrounds match.

**Data source:** API-based (HSReplay.net Tier7 API)

**Key files:**
- `Controls/Overlay/Battlegrounds/HeroPicking/BattlegroundsHeroPickingViewModel.cs`
- `Controls/Overlay/Battlegrounds/HeroPicking/BattlegroundsSingleHeroViewModel.cs`

**API endpoint:** `Client.GetTier7HeroPickStats()` / `Client.GetTier7DuosHeroPickStats()`

**Linux notes:** Fully portable - only requires API access.

---

## 2. Quest Picking Stats Overlay

**What it does:** Shows statistics for quest rewards including average placement and pick rates when quests are offered. Helps players evaluate which quest reward to choose.

**When shown:** When quest choices appear (Turn 4 for 3 quests, Turn 1 for 2 quests in some modes).

**Data source:** API-based (HSReplay.net Tier7 API)

**Key files:**
- `Controls/Overlay/Battlegrounds/QuestPicking/BattlegroundsQuestPickingViewModel.cs`
- `Controls/Overlay/Battlegrounds/QuestPicking/BattlegroundsSingleQuestViewModel.cs`

**API endpoint:** `Client.GetTier7QuestPickStats()`

**Linux notes:** Fully portable - only requires API access.

---

## 3. Trinket Picking Stats Overlay

**What it does:** Displays statistics for trinket choices including tier rating, average placement, and pick rates during trinket selection.

**When shown:** When trinket choices appear in-game.

**Data source:** API-based (HSReplay.net Tier7 API)

**Key files:**
- `Controls/Overlay/Battlegrounds/TrinketPicking/BattlegroundsTrinketPickingViewModel.cs`
- `Controls/Overlay/Battlegrounds/TrinketPicking/BattlegroundsSingleTrinket.xaml.cs`

**API endpoint:** `Client.GetTier7TrinketPickStats()`

**Linux notes:** Fully portable - only requires API access.

---

## 4. Bob's Buddy Combat Simulator

**What it does:** Simulates combat outcomes and displays win/tie/loss percentages, lethal chances, and damage distribution before and during combat. Uses Monte Carlo simulation with 10,000+ iterations.

**When shown:** 
- During combat phase (real-time simulation results)
- During shopping phase (shows last combat outcome)

**Data source:** Log-based (board state from entities) + closed-source simulation DLL

**Key files:**
- `BobsBuddy/BobsBuddyInvoker.cs`
- `BobsBuddy/BobsBuddyState.cs`
- `BobsBuddy/BobsBuddyUtils.cs`

**Output format:**
- Win/Tie/Loss percentages (e.g., "45.3%")
- Player/Opponent lethal chances
- Average damage dealt/taken (80th percentile range)

**Linux notes:** Board state extraction is portable (log-based). Simulation engine (BobsBuddy.dll) must be reimplemented in Rust.

**STATUS (Sep 2026): IMPLEMENTED — an HDT-analysis doc, kept in original form above; the shipped implementation is described in `../features.md` item 4.** Shipped as Firestone's open-source simulator (`@firestone-hs/simulate-bgs-battle`, pinned 1.1.724) in a Node sidecar (`sidecar/`, JSON-lines over stdio, worker pool) owned by `src/services/simulator.rs`, fed by a log→`BgsBattleInfo` mapper (`src/services/sim_mapper.rs`: boards, keywords, enchantment merge, trinkets + globalInfo, dead minions excluded, cardId validation). Deliberate sim-input exclusions: hero powers, quests/anomalies, `validTribes`. Panel: W/T/L % + color bar, shop-dimmed, `>99%`/`<1%` honesty rule. Mid-combat reruns (2 s debounce, 4/combat cap, `mid_combat_reruns`, default ON) re-simulate inside the watched-combat window. Measured accuracy 14/16 with reruns (was 1/16); remaining gaps in `../tech-debt.md`.

---

## 5. Minions/Cards Browser

**What it does:** Interactive browser showing all available minions in the current game, filterable by:
- Tavern tier (1-7)
- Minion type/tribe (Beasts, Demons, Dragons, etc.)
- Keywords (Battlecry, Deathrattle, Divine Shield, etc.)

Also shows spells and buddies.

**When shown:** During any Battlegrounds match via the top bar toggle.

**Data source:** Local database (BattlegroundsDb.cs with HearthDb card data)

**Key files:**
- `Controls/Overlay/Battlegrounds/Minions/BattlegroundsMinionsViewModel.cs`
- `Hearthstone/BattlegroundsDb.cs`

**Linux notes:** Fully portable - uses local card database. Need to bundle HearthDb data or use JSON export.

---

## 6. Session Recap Panel

**What it does:** Tracks and displays:
- Available and banned minion types for current game
- MMR progression (start vs current)
- Recent game history (up to 8 games)
- Composition stats (first place comps)

**When shown:** During Battlegrounds matches and in the dedicated session window.

**Data source:** 
- Memory-based: MMR info (NOT portable)
- Local storage: Game history (portable)
- API: Composition stats (portable)

**Key files:**
- `Controls/Overlay/Battlegrounds/Session/BattlegroundsSessionViewModel.cs`
- `Utility/Battlegrounds/BattlegroundsLastGames.cs`

**Linux notes:** Partially portable. MMR tracking requires memory reading (not available). Game history and API features work.

---

## 7. Opponent Board History

**What it does:** Shows the last known board state of opponents, including:
- Minions with stats (attack/health)
- Triples per tier
- Tavern tier upgrade timing
- Age of the snapshot (turns since last seen)

**When shown:** When hovering over opponent portraits on the leaderboard.

**Data source:** Memory-based (board state snapshots during combat via HearthMirror)

**Key files:**
- `Controls/Overlay/Battlegrounds/BattlegroundsOpponentInfo.xaml.cs`
- `Hearthstone/BattlegroundsBoardState.cs`

**Linux notes:** NOT portable - requires memory reading to capture opponent boards during combat. This is a major feature gap for Linux.

**STATUS (Sep 2026): IMPLEMENTED WITHOUT MEMORY READING — an HDT-analysis doc, kept in original form above; the shipped implementation is described in `../features.md` item 7.** Log-based: the `OpponentBoards` service (`src/services/opponent_board/`) keeps per-player board snapshots from the Power.log stream (SQLite history, catchup capture with deferred retries + final pass); popup shows log-derived card tiles with HearthstoneJSON art (`CardArtService`, cached under `~/.cache/battlegrounds-tracker/art/`), circular crops, stat gems, keyword pips, staleness label "Turn N (last seen)", and ghost-hero resolution for dead opponents ("Ghost (eliminated)"). The earlier screenshot pipeline was removed entirely.

---

## 8. Turn Counter

**What it does:** Displays the current turn number in Battlegrounds format (combat rounds, not Hearthstone turns).

**When shown:** During Battlegrounds matches.

**Data source:** Log-based (GAME_ENTITY turn tag)

**Linux notes:** Fully portable.

---

## 9. Tier 7 Pre-Lobby Panel

**What it does:** Shows in the Battlegrounds lobby:
- Subscription status (Tier7 subscriber vs free trials)
- All-time high MMR
- Trial uses remaining
- Sale/promotion notifications

**When shown:** In the Battlegrounds game mode selection screen.

**Data source:** API-based (HSReplay.net account data)

**Key files:**
- `Controls/Overlay/Battlegrounds/Tier7/Tier7PreLobbyViewModel.cs`
- `HsReplay/Tier7Trial.cs`

**Linux notes:** Fully portable - API-based.

---

## 10. Composition Guides

**What it does:** Provides strategic guides for endgame compositions including:
- Tier rankings (S, A, B, C, D)
- Key minions for each comp
- "When to commit" triggers
- Detailed strategy text

**When shown:** Via the Comps tab in the top bar during matches.

**Data source:** API-based (HSReplay.net composition guides API)

**Key files:**
- `Controls/Overlay/Battlegrounds/Guides/BattlegroundsCompsGuidesViewModel.cs`
- `Controls/Overlay/Battlegrounds/Guides/Comps/BattlegroundsCompGuideViewModel.cs`

**Linux notes:** Fully portable - API-based.

---

## 11. Hero Guides

**What it does:** Provides strategy guides for each hero including tips, strengths, weaknesses, and recommended playstyles.

**When shown:** Via the Heroes tab in guides panel and after hero selection.

**Data source:** API-based (HSReplay.net hero guides API)

**Key files:**
- `Controls/Overlay/Battlegrounds/Guides/Heroes/BattlegroundsHeroGuideListViewModel.cs`
- `Controls/Overlay/Battlegrounds/Guides/Heroes/BattlegroundsHeroGuidesApi.cs`

**API endpoint:** `https://hsreplay.net/api/v1/battlegrounds/hero_guides/`

**Linux notes:** Fully portable - public API, no auth required.

---

## 12. Tavern Markers (Minion Pinning)

**What it does:** Allows players to:
- Pin/mark specific minions to track in shop
- Filter by minion type (auto-highlight)
- Show recommended minions based on selected composition guides

**When shown:** During the shopping phase when viewing Bob's tavern.

**Data source:** Memory-based (shop state via HearthMirror) + User selections

**Key files:**
- `Controls/Overlay/Battlegrounds/MinionPinning/BattlegroundsMinionPinningViewModel.cs`
- `Controls/Overlay/Battlegrounds/MinionPinning/BattlegroundsMinionPinningCard.xaml.cs`

**Linux notes:** NOT portable - requires memory reading to detect shop contents.

---

## 13. Inspiration Feature

**What it does:** Shows example final boards from high-MMR players who used similar key minions, helping players visualize potential endgame strategies.

**When shown:** When clicking on a minion during shopping phase (Tier7 feature).

**Data source:** API-based (HSReplay.net inspiration API)

**Key files:**
- `Controls/Overlay/Battlegrounds/Inspiration/BattlegroundsInspirationViewModel.cs`
- `Controls/Overlay/Battlegrounds/Inspiration/BattlegroundsInspirationApi.cs`

**API endpoint:** `POST https://hsreplay.net/api/v1/battlegrounds/inspiration/`

**Linux notes:** Fully portable - API-based.

---

## 14. Hero Panel Toast

**What it does:** Shows a clickable notification after hero selection that links to detailed hero picker stats on HSReplay.net.

**When shown:** After hero picking phase completes.

**Data source:** Log-based (detected hero IDs from entity creation)

**Key files:**
- `Controls/Overlay/BattlegroundsHeroPanel.xaml.cs`

**Linux notes:** Fully portable.

---

## 15. Anomaly Guides

**What it does:** Provides information about the current game's anomaly, including how it affects gameplay strategies.

**When shown:** In the guides panel during matches with anomalies.

**Data source:** API-based + Local card database

**Key files:**
- `Controls/Overlay/Battlegrounds/Guides/Anomalies/BattlegroundsAnomalyGuideListViewModel.cs`

**API endpoint:** `https://hsreplay.net/api/v1/battlegrounds/anomaly_guides/`

**Linux notes:** Fully portable.

---

## 16. Quest Guides

**What it does:** Shows detailed guide information for quest rewards.

**When shown:** In the guides panel when quests are available.

**Data source:** API-based

**Key files:**
- `Controls/Overlay/Battlegrounds/Guides/Quests/BattlegroundsQuestGuideListViewModel.cs`
- `Controls/Overlay/Battlegrounds/Guides/Quests/BattlegroundsQuestGuideViewModel.cs`

**API endpoint:** `https://hsreplay.net/api/v1/battlegrounds/quest_guides/`

**Linux notes:** Fully portable.

---

## 17. Trinket Guides

**What it does:** Shows detailed guide information for trinkets.

**When shown:** In the guides panel when viewing trinkets.

**Data source:** API-based

**Key files:**
- `Controls/Overlay/Battlegrounds/Guides/Trinkets/BattlegroundsTrinketGuideListViewModel.cs`

**API endpoint:** `https://hsreplay.net/api/v1/battlegrounds/trinket_guides/`

**Linux notes:** Fully portable.

---

## 18. Composition Stats (Session)

**What it does:** Shows top compositions by popularity and average placement for the current lobby's minion pool.

**When shown:** In the session recap panel during matches.

**Data source:** API-based (HSReplay.net composition stats)

**Key files:**
- `Controls/Overlay/Battlegrounds/Composition/BattlegroundsCompositionPopularityViewModel.cs`
- `Controls/Overlay/Battlegrounds/Composition/BattlegroundsCompositionStatsRowViewModel.cs`

**API endpoint:** `Client.GetTier7CompStats()`

**Linux notes:** Fully portable - API-based.

---

## 19. Dead Opponents Tracking

**What it does:** Shows how many turns each eliminated opponent has been dead.

**When shown:** On the leaderboard next to eliminated players.

**Data source:** Log-based (tracks elimination events via entity tags)

**Linux notes:** Fully portable.

---

## 20. Duos Support

**What it does:** Full support for Battlegrounds Duos mode including:
- Teammate board state tracking
- Modified Bob's Buddy simulations for Duos
- Duos-specific card handling

**When shown:** During Battlegrounds Duos matches.

**Data source:** Memory-based (teammate boards) + Log-based (general game state)

**Key files:**
- `Hearthstone/BattlegroundsDuosBoardState.cs`
- `HearthWatcher/BattlegroundsTeammateBoardStateWatcher.cs`

**Linux notes:** Partially portable. Log-based features work. Teammate board tracking requires memory reading.

---

## Linux Portability Summary

### Fully Portable (Log + API based)
- Hero/Quest/Trinket picking stats
- Turn counter
- Minions browser
- All guides (hero, quest, trinket, anomaly, composition)
- Inspiration feature
- Hero panel toast
- Dead tracking
- Composition stats
- Session game history
- Tier 7 pre-lobby

### Needs Reimplementation
- ~~Bob's Buddy combat simulator (closed-source DLL)~~ — SOLVED differently: Firestone's
  open-source simulator (`@firestone-hs/simulate-bgs-battle`) is used as a Node
  sidecar; no reimplementation in Rust was needed. See `features.md` item 4.

### ~~NOT Portable (Memory-based)~~
- ~~Opponent board history~~ — SOLVED log-only: per-player board snapshots
  from the Power.log entity stream (SQLite history, card art via
  HearthstoneJSON). See `features.md` item 7.
- MMR display
- Available races detection
- Tavern markers (shop contents)
- Teammate board tracking (Duos)

### Workarounds Needed
- **Available races:** Can potentially infer from offered minions in shop, or require manual input
- **MMR:** Not critical - can track relative performance via placements
- ~~**Opponent boards:** Major feature gap - no known workaround without memory access~~ —
  SOLVED: log-based board snapshots (see above).

---

## Priority for Linux Implementation

### Phase 1 (MVP)
1. Turn counter
2. Hero picking stats
3. Quest picking stats  
4. Trinket picking stats
5. Minions browser
6. All guides

### Phase 2 (Combat Sim)
7. Bob's Buddy reimplementation
8. Composition stats

### Phase 3 (Session)
9. Session game history
10. Dead tracking

### Phase 4 (Nice to Have)
11. Inspiration
12. Tier 7 pre-lobby

### Likely Not Implementable
- Opponent board history
- Tavern markers
- Duos teammate tracking
