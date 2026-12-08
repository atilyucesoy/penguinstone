## Context

The Battlegrounds Tracker currently provides real-time overlays during gameplay but has no persistence layer. All game data is lost when the tracker exits. The application uses:

- GTK4 with layer-shell for Wayland overlays
- Async channels for UI updates (async-channel crate)
- GameController emitting StateChange events
- ViewModel pattern for UI state management

The tracker already detects game end via `StateChange::GameEnded { placement }` but doesn't record this anywhere.

## Goals / Non-Goals

**Goals:**
- Persist game results to SQLite database
- Display running session statistics in an overlay panel
- Support session reset (start fresh stats)
- Survive tracker restarts (reload current session)
- Follow XDG base directory specification for data/config

**Non-Goals:**
- MMR tracking (not available from logs reliably)
- Historical trend analysis / charts
- Cloud sync or export functionality
- Multi-account support
- Detailed game replay data (minion compositions, etc.)

## Decisions

### 1. SQLite with rusqlite (bundled)

**Choice**: Use `rusqlite` with the `bundled` feature.

**Alternatives Considered**:
- **sled** (embedded key-value): Simpler API but less suitable for relational queries (aggregations, filtering by date)
- **External PostgreSQL/MySQL**: Overkill for single-user desktop app, adds deployment complexity

**Rationale**: SQLite is the standard for desktop app persistence. The `bundled` feature compiles SQLite into the binary, avoiding system dependency issues. Relational model fits game records well (queries like "avg placement this session" are natural SQL).

### 2. Single Database File

**Choice**: Store everything in `$XDG_DATA_HOME/battlegrounds-tracker/tracker.db`

**Rationale**: Simple to manage, backup, and migrate. Sessions are logical groupings within the DB, not separate files.

### 3. Session as Logical Boundary (not Physical)

**Choice**: A session is a row in `sessions` table with a start timestamp. Games reference the current session ID.

**Alternatives Considered**:
- **New DB per session**: Complicates queries across sessions, harder to manage
- **Session as in-memory only**: Loses state on restart

**Rationale**: Persisting sessions allows resuming after crash/restart. The "current session" is simply the most recent session row. Users can start a new session which creates a new row.

### 4. Game Recording at GameEnded Event

**Choice**: Record game when `StateChange::GameEnded` fires, using data from GameState.

**Data to Record**:
- `hero_card_id`: From local player's hero entity
- `placement`: From GameEnded event (1-8)
- `duration_secs`: Calculated from game start time
- `session_id`: Current active session
- `played_at`: Timestamp

**Rationale**: GameEnded already contains placement. Hero card ID is tracked in BgPlayer. This is the natural point to persist.

### 5. SessionViewModel Pattern

**Choice**: Create `SessionViewModel` following existing `HeroPickingViewModel` pattern.

**Fields**:
- `games_played: u32`
- `total_placement: u32` (for avg calculation)
- `top4_count: u32`
- `first_place_count: u32`
- `current_session_id: i64`

**Rationale**: Consistent with existing architecture. ViewModel owns computed state, panel renders it.

### 6. Session Panel Position

**Choice**: Position at bottom-left corner of game window.

**Rationale**: Top-left has hero picker, top-right has turn counter, bottom-right often has shop button. Bottom-left is least intrusive.

### 7. Config File Format (JSON)

**Choice**: Use JSON via serde for `config.json` at `$XDG_CONFIG_HOME/battlegrounds-tracker/`.

**Initial Config Fields**:
- `show_session_panel: bool` (default: true)
- `auto_start_session: bool` (default: true)

**Rationale**: JSON is human-readable and easy to edit. Serde integration is trivial. Future config options can be added without migration complexity.

## Database Schema

```sql
-- Sessions table
CREATE TABLE sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    started_at TEXT NOT NULL,  -- ISO8601 timestamp
    ended_at TEXT,             -- NULL if still active
    notes TEXT                 -- Optional user notes
);

-- Game records table
CREATE TABLE games (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES sessions(id),
    hero_card_id TEXT NOT NULL,
    placement INTEGER NOT NULL CHECK (placement >= 1 AND placement <= 8),
    duration_secs INTEGER,
    played_at TEXT NOT NULL,   -- ISO8601 timestamp
    FOREIGN KEY (session_id) REFERENCES sessions(id)
);

-- Index for session queries
CREATE INDEX idx_games_session ON games(session_id);
CREATE INDEX idx_games_played_at ON games(played_at);
```

## Risks / Trade-offs

### [Database Corruption] → Backups
SQLite can corrupt under extreme conditions (power loss during write). Mitigation: Use WAL mode for better crash recovery. Consider periodic backups.

### [Session Loss on First Run] → Graceful Init
If no session exists, auto-create one. Never leave the app in a "no session" state.

### [Hero Card ID Missing] → Fallback
If hero_card_id is unknown at game end (edge case during catchup), store "UNKNOWN" rather than failing.

### [Large Database Over Time] → Acceptable
Even with 10 games/day for a year (3650 games), the DB will be tiny (<1MB). No pagination needed for MVP.

## Data Flow

```
GameController::process_event()
    ↓
StateChange::GameEnded { placement }
    ↓
main.rs handler
    ↓
Database::record_game(session_id, hero_card_id, placement, duration)
    ↓
SessionViewModel::add_game(placement)
    ↓
SessionPanel::update() (via async channel)
```

## Migration Plan

1. Add rusqlite and directories dependencies
2. Create database module with schema init
3. On first run, create DB and initial session
4. Wire GameEnded handling to record games
5. Add SessionViewModel and SessionPanel
6. Add config persistence

No breaking changes to existing functionality. Purely additive.

## Open Questions

1. **Should session panel show during hero selection?** Leaning yes, so users see their session stats before committing to a hero.

2. **Session end behavior?** When user clicks "New Session", do we end the current session (set ended_at) or just create a new one? Leaning: end current, create new.

3. **What triggers session auto-creation on startup?** If last session was created >24 hours ago, auto-create new one? Or always continue last session until manual reset? Leaning: always continue, let user decide when to reset.
