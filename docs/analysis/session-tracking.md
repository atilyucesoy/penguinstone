# Session Tracking & Statistics System Analysis

This document analyzes the session tracking and statistics system in Hearthstone Deck Tracker (HDT), focusing on Battlegrounds-specific functionality.

## Overview

HDT's session tracking system manages:
- Game statistics collection and storage
- Session grouping (consecutive games)
- MMR tracking before/after games
- Replay recording and upload
- Historical data persistence

## Session Definition

### What Constitutes a Session

A session is a series of consecutive Battlegrounds games. HDT defines session boundaries based on:

1. **Time Gap**: More than 2 hours between games starts a new session
2. **MMR Reset**: Rating drops below 500 AND difference > 500 points

```
Session Logic (BattlegroundsSessionViewModel.cs:365-413):
- ts.TotalHours >= 2 → New session
- rating < 500 && ratingDiff > 500 → New session (seasonal reset)
```

### Session Display Limits

- **Maximum games shown**: 8 per session
- **Auto-cleanup**: Games older than 7 days are deleted

## Data Structures

### GameStats (Primary Game Record)

**File**: `Hearthstone Deck Tracker/Stats/GameStats.cs:38-652`

```csharp
public class GameStats : INotifyPropertyChanged
{
    // Core fields
    public Guid GameId;
    public string? PlayerHero;
    public string? OpponentHero;
    public GameMode GameMode;
    public GameResult Result;
    public int Turns;
    public DateTime StartTime;
    public DateTime EndTime;
    public string? ReplayFile;
    
    // Battlegrounds-specific (lines 220-254)
    public int BattlegroundsRating;
    public int BattlegroundsRatingAfter;
    public HashSet<Race>? BattlegroundsRaces;
    public BattlegroundsLobbyDetails? BattlegroundsDetails;
    
    // Replay integration
    public HsReplayInfo HsReplay;
}
```

### BattlegroundsLobbyDetails

**File**: `Hearthstone Deck Tracker/Stats/GameStats.cs:29-36`

```csharp
public class BattlegroundsLobbyDetails
{
    public List<int> LobbyRawHeroDbfIds;     // All heroes in lobby
    public int? FriendlyPlayerEntityId;
    public int? FriendlyRawHeroDbfId;
    public int? FinalPlacement;               // 1-8 (solo) or 1-4 (duos)
    public int? AnomalyDbfId;                 // Current anomaly
}
```

### GameItem (Battlegrounds Session Item)

**File**: `Hearthstone Deck Tracker/Utility/Battlegrounds/BattlegroundsLastGames.cs:100-149`

```csharp
public class GameItem
{
    public string? Player;        // Account ID (Hi_Lo format)
    public string? StartTime;     // ISO 8601 format
    public string? EndTime;
    public string? Hero;          // Hero card ID
    public int Rating;            // MMR before game
    public int RatingAfter;       // MMR after game
    public int Placement;         // Final placement
    public FinalBoardItem? FinalBoard;
    public bool FriendlyGame;     // Casual/practice game
    public bool Duos;             // Duos mode flag
}
```

### FinalBoardItem (Board State)

**File**: `Hearthstone Deck Tracker/Utility/Battlegrounds/BattlegroundsLastGames.cs:151-205`

```csharp
public class FinalBoardItem
{
    public List<MinionItem> Minions;
}

public class MinionItem
{
    public string? CardId;
    public Dictionary<int, int> Tags;  // All game tags (attack, health, etc.)
}
```

## Storage System

### Storage Format

HDT uses **XML serialization** via `XmlManager<T>` for all persistent data.

### Storage Files

| File | Location | Purpose |
|------|----------|---------|
| `DeckStats.xml` | `Config.Instance.DataDir` | Per-deck game statistics |
| `DefaultDeckStats.xml` | `Config.Instance.DataDir` | Games without assigned decks |
| `BgsLastGames.xml` | `Config.AppDataPath` | Battlegrounds session games |
| `LastGames.xml` | `Config.AppDataPath` | Recent games (max 10) |

### Storage Classes

#### DeckStatsList

**File**: `Hearthstone Deck Tracker/Stats/DeckStatsList.cs:17`

```csharp
public class DeckStatsList
{
    public Dictionary<Guid, DeckStats> DeckStats;
    
    public void Save()
    {
        XmlManager<DeckStatsList>.Save(FilePath, this);
    }
}
```

#### BattlegroundsLastGames

**File**: `Hearthstone Deck Tracker/Utility/Battlegrounds/BattlegroundsLastGames.cs:15`

```csharp
public class BattlegroundsLastGames
{
    public static BattlegroundsLastGames Instance;
    public List<GameItem> Games;
    
    public void AddGame(
        DateTime startTime,
        DateTime endTime,
        string heroCardId,
        int rating,
        int ratingAfter,
        int placement,
        IEnumerable<Entity>? finalBoard,
        bool friendlyGame,
        bool duos)
    {
        var game = new GameItem
        {
            Player = GetCurrentAccountId(),
            StartTime = startTime.ToString("O"),
            EndTime = endTime.ToString("O"),
            Hero = heroCardId,
            Rating = rating,
            RatingAfter = ratingAfter,
            Placement = placement,
            FinalBoard = ConvertFinalBoard(finalBoard),
            FriendlyGame = friendlyGame,
            Duos = duos
        };
        
        Games.Add(game);
        Save();
    }
}
```

## Battlegrounds Stats Tracked

### Per-Game Statistics

| Statistic | Source | Storage Field |
|-----------|--------|---------------|
| Hero | Log parsing | `GameItem.Hero` |
| Start/End time | System clock | `GameItem.StartTime/EndTime` |
| MMR before | Memory reading | `GameItem.Rating` |
| MMR after | Memory reading | `GameItem.RatingAfter` |
| Final placement | Log parsing | `GameItem.Placement` |
| Final board | Entity tracking | `GameItem.FinalBoard` |
| Game mode (Duos) | Log parsing | `GameItem.Duos` |
| Friendly game | Detection logic | `GameItem.FriendlyGame` |
| Available races | Memory reading | `BattlegroundsRaces` |
| Anomaly | Log parsing | `AnomalyDbfId` |

### Session-Level Statistics

Calculated from game history:

- **Session start MMR**: First game's `Rating` in session
- **Current MMR**: Latest game's `RatingAfter`
- **MMR delta per game**: `RatingAfter - Rating`
- **Games played**: Count of games in session
- **Composition stats**: From Tier7 API (not stored locally)

## MMR Tracking

### Pre-Game Rating

**Captured via**: `CacheBattlegroundsRatingInfo()` in `GameV2.cs:389`

```csharp
public void CacheBattlegroundsRatingInfo()
{
    _battlegroundsRatingInfo = Reflection.Client.GetBattlegroundsRatingInfo();
}
```

Uses HearthMirror memory reading to get:
- Solo rating
- Duos rating

### Post-Game Rating

**Retrieved via**: `UpdatePostGameBattlegroundsRating()` in `Core.cs:260-268`

```csharp
public async Task UpdatePostGameBattlegroundsRating()
{
    var ratingChange = Reflection.Client.GetBaconRatingChangeData();
    if (ratingChange != null)
    {
        Game.CurrentGameStats.BattlegroundsRatingAfter = ratingChange.NewRating;
    }
}
```

### MMR Display Logic

```csharp
// BattlegroundsGameViewModel.cs:109-117
public string MMRDeltaText
{
    get
    {
        var delta = RatingAfter - Rating;
        if (Math.Abs(delta) > 500)
            return "-";  // Invalid data or friendly game
        return delta > 0 ? $"+{delta}" : delta.ToString();
    }
}
```

**Color coding**:
- Green: Positive delta
- Red: Negative delta
- White: Neutral or invalid

## Game Lifecycle

### Game Start

**Handler**: `GameEventHandler.HandleGameStart()` at line 576

```
1. Reset game state, timers, UI
2. Cache match info, game type, spectator status
3. Create new GameStats object (GameV2.cs:429)
4. For Battlegrounds:
   - Initialize BattlegroundsDetails (line 646)
   - Cache pre-game MMR
5. Update session view model
```

### Game End

**Handler**: `GameEventHandler` at lines ~960-1060

```
1. Determine game result (Win/Loss/Draw)
2. Assign deck (or default deck) to game stats
3. For Battlegrounds:
   a. RecordBattlegroundsGame() (lines 1071-1109)
      - BattlegroundsLastGames.Instance.AddGame()
      - Saves to BgsLastGames.xml
   b. UpdatePostGameBattlegroundsRating()
   c. BattlegroundsSessionViewModel.OnGameEnd()
4. Save replays (ReplayMaker)
5. Upload to HSReplay if enabled
```

### Recording Battlegrounds Game

**Method**: `RecordBattlegroundsGame()` at lines 1071-1109

```csharp
BattlegroundsLastGames.Instance.AddGame(
    startTime,
    endTime,
    heroCardId,
    rating,
    ratingAfter,
    placement,
    finalBoard,
    friendlyGame,
    duos
);
```

## Replay System

### Local Replay Storage

**File**: `Hearthstone Deck Tracker/Replay/ReplayMaker.cs:20`

- **Format**: `.hdtreplay` (ZIP archive containing `output_log.txt`)
- **Location**: `Config.Instance.ReplayDir`

```csharp
public static string SaveToDisk(...)
{
    var fileName = $"{playerName}({playerHero}) vs {opponentName}({opponentHero}) {DateTime.Now:HHmm-ddMMyy}";
    // Creates compressed ZIP containing power log
    // Returns path to .hdtreplay file
}
```

### HSReplay.net Integration

**File**: `Hearthstone Deck Tracker/HsReplay/LogUploader.cs:19`

```csharp
public static async Task<UploadResult> Upload(string logPath)
{
    // Validate log
    if (!LogValidator.Validate(logPath))
        return UploadResult.Invalid;
    
    // Upload to HSReplay
    var response = await Api.UploadLog(logPath);
    
    // Store result in GameStats
    gameStats.HsReplay = new HsReplayInfo
    {
        UploadId = response.UploadId,
        ReplayUrl = response.ReplayUrl
    };
}
```

### HsReplayInfo Structure

**File**: `Hearthstone Deck Tracker/HsReplay/Utility/HsReplayInfo.cs:7`

```csharp
public class HsReplayInfo
{
    public string? UploadId;
    public int UploadTries;
    public bool Unsupported;
    public string? ReplayUrl;
    public bool Uploaded => !string.IsNullOrEmpty(UploadId);
}
```

## Data Flow Diagram

```
Game Start (HandleGameStart)
    │
    ▼
GameStats Created (new GameStats in GameV2.Reset)
    │
    ▼
Game Progress (entities tracked, turns counted)
    │
    ▼
Game End (HandleGameEnd)
    │
    ├──▶ For Battlegrounds:
    │       │
    │       ├──▶ RecordBattlegroundsGame()
    │       │       - BattlegroundsLastGames.Instance.AddGame()
    │       │       - Saves to BgsLastGames.xml
    │       │
    │       ├──▶ UpdatePostGameBattlegroundsRating()
    │       │
    │       └──▶ BattlegroundsSessionViewModel.OnGameEnd()
    │               - Updates UI with new rating/game
    │
    ├──▶ SaveReplays()
    │       - ReplayMaker.SaveToDisk() → .hdtreplay file
    │       - LogUploader.Upload() → HSReplay.net
    │
    ├──▶ Assign to Deck/DefaultDeckStats
    │       - DeckStatsList.Save() or DefaultDeckStats.Save()
    │
    └──▶ LastGames.Instance.Add()
            - Saves to LastGames.xml
```

## Key Source Files

| Component | File Path | Key Lines |
|-----------|-----------|-----------|
| Session ViewModel | `Controls/Overlay/Battlegrounds/Session/BattlegroundsSessionViewModel.xaml.cs` | Class: 30, Update: 54, SessionLogic: 365-413 |
| Game ViewModel | `Controls/Overlay/Battlegrounds/Session/BattlegroundsGameViewModel.cs` | Class: 17, MMR: 61-63, 109-117 |
| Session Window | `Windows/BattlegroundsSessionWindow.xaml.cs` | Class: 10 |
| GameStats | `Stats/GameStats.cs` | Class: 38, BG Fields: 220-254 |
| BG Last Games | `Utility/Battlegrounds/BattlegroundsLastGames.cs` | Class: 15, AddGame: 56-71, GameItem: 100-149 |
| DeckStatsList | `Stats/DeckStatsList.cs` | Class: 17, Save: 100-104 |
| DefaultDeckStats | `Stats/DefaultDeckStats.cs` | Class: 14, Save: 106 |
| LastGames | `Stats/LastGames.cs` | Class: 18, Add: 82-90 |
| ReplayMaker | `Replay/ReplayMaker.cs` | Class: 20, SaveToDisk: 22-55 |
| LogUploader | `HsReplay/LogUploader.cs` | Class: 19, Upload: 23-50 |
| GameEventHandler | `GameEventHandler.cs` | HandleGameStart: 576, RecordBG: 1071-1109 |
| GameV2 | `Hearthstone/GameV2.cs` | CreateGameStats: 429, BgRating: 299-302 |

## Linux Port Considerations

### Fully Portable

- Session logic (time gaps, MMR reset detection)
- Game recording structure
- XML storage format
- Replay file format
- HSReplay upload

### Requires Alternative Approach

| Feature | HDT Method | Linux Alternative |
|---------|------------|-------------------|
| Pre-game MMR | Memory reading | Manual entry or API lookup |
| Post-game MMR | Memory reading | Parse from game end screen (if logged) or API |
| Account ID | Memory reading | Config file or Blizzard API |

### Recommended Storage for Linux

Consider using:
- **SQLite**: More robust than XML for queries
- **JSON**: Better cross-platform tooling than XML
- **Same directory structure**: `~/.local/share/battlegrounds-tracker/`

### Data Schema for Linux Port

```rust
// Suggested Rust structures

#[derive(Serialize, Deserialize)]
struct BattlegroundsGame {
    id: Uuid,
    hero_card_id: String,
    start_time: DateTime<Utc>,
    end_time: DateTime<Utc>,
    rating: Option<i32>,
    rating_after: Option<i32>,
    placement: u8,
    final_board: Vec<BoardMinion>,
    duos: bool,
    anomaly_dbf_id: Option<i32>,
}

#[derive(Serialize, Deserialize)]
struct BoardMinion {
    card_id: String,
    attack: i32,
    health: i32,
    golden: bool,
    // Additional tags as needed
}

#[derive(Serialize, Deserialize)]
struct Session {
    games: Vec<BattlegroundsGame>,
    start_rating: Option<i32>,
}
```
