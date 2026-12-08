//! SQLite persistence for opponent board snapshots.
//!
//! Single table `opponent_boards`, one row per (game, player, turn) capture.
//! The database is opened through `rusqlite` (bundled SQLite) with a
//! `Mutex`-guarded connection; every public method takes `&self` and only
//! holds the lock for the statement's duration.

use std::path::Path;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use rusqlite::Connection;
use thiserror::Error;

use super::snapshot::{BoardSnapshot, MinionSnapshot};

/// Store-level failures (open, schema, insert, query).
#[derive(Debug, Error)]
pub enum OpponentBoardStoreError {
    /// SQLite error.
    #[error("opponent board store: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// A stored minions JSON column failed to deserialize.
    #[error("corrupt minions JSON in opponent_boards row: {0}")]
    CorruptMinions(#[from] serde_json::Error),
}

/// Guarded SQLite store for opponent board snapshots.
pub struct OpponentBoardStore {
    conn: Mutex<Connection>,
}

impl OpponentBoardStore {
    /// Open (creating parent directories and schema as needed) the store
    /// at `db_path`.
    ///
    /// # Errors
    ///
    /// [`OpponentBoardStoreError::Sqlite`] when the file cannot be opened or
    /// the schema cannot be created.
    pub fn open(db_path: &Path) -> Result<Self, OpponentBoardStoreError> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                rusqlite::Error::SqliteFailure(
                    rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CANTOPEN),
                    Some(e.to_string()),
                )
            })?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS opponent_boards (
                id             INTEGER PRIMARY KEY AUTOINCREMENT,
                game_id        TEXT NOT NULL,
                player_number  INTEGER NOT NULL,
                hero_card_id   TEXT NOT NULL,
                hp_left        INTEGER NOT NULL,
                turn           INTEGER NOT NULL,
                minions_json   TEXT NOT NULL,
                captured_at    TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_opponent_boards_game_player
                ON opponent_boards (game_id, player_number, turn);",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Insert one snapshot.
    ///
    /// # Errors
    ///
    /// [`OpponentBoardStoreError::Sqlite`] on statement failure.
    pub fn insert(&self, snapshot: &BoardSnapshot) -> Result<(), OpponentBoardStoreError> {
        let minions_json = serde_json::to_string(&snapshot.minions)
            .map_err(OpponentBoardStoreError::CorruptMinions)?;
        let conn = self.conn.lock().expect("opponent board store poisoned");
        conn.execute(
            "INSERT INTO opponent_boards
                (game_id, player_number, hero_card_id, hp_left, turn, minions_json, captured_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            rusqlite::params![
                snapshot.game_id,
                snapshot.player_number,
                snapshot.hero_card_id,
                snapshot.hp_left,
                snapshot.turn,
                minions_json,
                snapshot.captured_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    /// Latest snapshot (highest turn, then highest rowid) for one player in
    /// one game.
    ///
    /// # Errors
    ///
    /// [`OpponentBoardStoreError`] on query or deserialization failure.
    pub fn latest_for_player(
        &self,
        game_id: &str,
        player_number: i32,
    ) -> Result<Option<BoardSnapshot>, OpponentBoardStoreError> {
        let conn = self.conn.lock().expect("opponent board store poisoned");
        let mut stmt = conn.prepare_cached(
            "SELECT game_id, player_number, hero_card_id, hp_left, turn, minions_json, captured_at
             FROM opponent_boards
             WHERE game_id = ?1 AND player_number = ?2
             ORDER BY turn DESC, id DESC LIMIT 1",
        )?;
        let mut rows = stmt.query(rusqlite::params![game_id, player_number])?;
        Ok(match rows.next()? {
            Some(row) => Some(row_to_snapshot(row)?),
            None => None,
        })
    }

    /// Full history for one player in one game, oldest first.
    ///
    /// # Errors
    ///
    /// [`OpponentBoardStoreError`] on query or deserialization failure.
    pub fn history_for_game(
        &self,
        game_id: &str,
        player_number: i32,
    ) -> Result<Vec<BoardSnapshot>, OpponentBoardStoreError> {
        let conn = self.conn.lock().expect("opponent board store poisoned");
        let mut stmt = conn.prepare_cached(
            "SELECT game_id, player_number, hero_card_id, hp_left, turn, minions_json, captured_at
             FROM opponent_boards
             WHERE game_id = ?1 AND player_number = ?2
             ORDER BY turn ASC, id ASC",
        )?;
        let mut rows = stmt.query(rusqlite::params![game_id, player_number])?;
        let mut history = Vec::new();
        while let Some(row) = rows.next()? {
            history.push(row_to_snapshot(row)?);
        }
        Ok(history)
    }
}

fn row_to_snapshot(row: &rusqlite::Row<'_>) -> Result<BoardSnapshot, OpponentBoardStoreError> {
    let minions: Vec<MinionSnapshot> = serde_json::from_str(&row.get::<_, String>(5)?)?;
    let captured_at = DateTime::parse_from_rfc3339(&row.get::<_, String>(6)?)
        .map(DateTime::<Utc>::from)
        .unwrap_or_else(|_| Utc::now());
    Ok(BoardSnapshot {
        game_id: row.get(0)?,
        player_number: row.get(1)?,
        hero_card_id: row.get(2)?,
        hp_left: row.get(3)?,
        // i64 → u32: stored value is always a u32 we wrote; clamp on the
        // (impossible) overflow rather than failing the whole row.
        turn: row.get::<_, i64>(4)?.try_into().unwrap_or(0),
        minions,
        captured_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(game_id: &str, player: i32, turn: u32, card: &str) -> BoardSnapshot {
        BoardSnapshot {
            game_id: game_id.into(),
            player_number: player,
            hero_card_id: "HERO_X".into(),
            hp_left: 33,
            turn,
            minions: vec![MinionSnapshot {
                card_id: card.into(),
                attack: 5,
                health: 4,
                golden: true,
                taunt: true,
                divine_shield: false,
                poisonous: false,
                venomous: true,
                windfury: false,
                reborn: false,
                cleave: false,
                stealth: false,
                board_position: 0,
            }],
            captured_at: Utc::now(),
        }
    }

    #[test]
    fn persistence_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = OpponentBoardStore::open(&dir.path().join("tracker.db")).expect("open store");

        store
            .insert(&snapshot("game-1", 5, 7, "MINION_TURN7"))
            .expect("insert 1");
        store
            .insert(&snapshot("game-1", 5, 9, "MINION_TURN9"))
            .expect("insert 2");
        store
            .insert(&snapshot("game-1", 6, 8, "MINION_P6"))
            .expect("insert other player");
        store
            .insert(&snapshot("game-2", 5, 7, "MINION_OTHER_GAME"))
            .expect("insert other game");

        // Latest per player.
        let latest = store
            .latest_for_player("game-1", 5)
            .expect("query")
            .expect("row exists");
        assert_eq!(latest.turn, 9);
        assert_eq!(latest.minions[0].card_id, "MINION_TURN9");
        assert!(store.latest_for_player("game-1", 99).expect("q").is_none());

        // Full history per game + player, oldest first.
        let history = store.history_for_game("game-1", 5).expect("query");
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].turn, 7);
        assert_eq!(history[1].turn, 9);
        assert!(history[1].minions[0].golden && history[1].minions[0].venomous);
        assert_eq!(store.history_for_game("game-2", 5).unwrap().len(), 1);
    }
}
