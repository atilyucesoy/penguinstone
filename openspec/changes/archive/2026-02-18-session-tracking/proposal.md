## Why

The tracker currently provides real-time information during games (turn counter, hero picking stats, opponent list) but loses all data when a game ends. Users have no way to track their performance over a gaming session, see trends in their placements, or review their game history. Session tracking is essential for players who want to measure improvement and understand their win rates.

## What Changes

- Add SQLite database for persistent storage of game records and session data
- Create SessionViewModel to track and compute session statistics in real-time
- Create SessionPanel UI overlay showing current session stats (games played, avg placement, top 4 rate)
- Add game recording when games end (hero played, final placement, MMR change if available)
- Implement session persistence across tracker restarts
- Add session reset functionality (manual new session)
- Store configuration in JSON file using XDG data directory conventions

## Capabilities

### New Capabilities

- `game-database`: SQLite database schema, migrations, and data access layer for storing game records
- `session-stats`: Session statistics calculation and real-time updates (avg placement, top 4%, games count)
- `session-panel`: GTK4 overlay panel displaying session statistics with styling
- `config-persistence`: Application configuration file management using XDG directories

### Modified Capabilities

- `game-controller`: Emit game result data (hero, placement, duration) when game ends for recording

## Impact

**New Files:**
- `src/data/database.rs` - SQLite connection, schema, migrations
- `src/data/game_record.rs` - GameRecord struct and queries
- `src/data/session.rs` - Session struct and stat calculations
- `src/data/config.rs` - Config struct with serde JSON persistence
- `src/ui/session_viewmodel.rs` - SessionViewModel for UI state
- `src/ui/panels/session.rs` - SessionPanel GTK4 widget

**Modified Files:**
- `src/controller.rs` - Add GameResult data to StateChange::GameOver
- `src/main.rs` - Initialize database, wire session tracking, save games on end
- `src/ui/mod.rs` - Export new session components
- `src/data/mod.rs` - New module for data layer

**Dependencies:**
- `rusqlite` with `bundled` feature for SQLite
- `directories` crate for XDG path resolution

**Database Location:**
- `$XDG_DATA_HOME/battlegrounds-tracker/tracker.db` (typically `~/.local/share/battlegrounds-tracker/`)

**Config Location:**
- `$XDG_CONFIG_HOME/battlegrounds-tracker/config.json` (typically `~/.config/battlegrounds-tracker/`)
