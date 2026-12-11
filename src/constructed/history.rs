//! SQLite persistence for Constructed (Standard / Wild / Twist / Arena) match
//! history, per-deck winrates, streaks, net score, and class matchup stats.
//!
//! Stored by default in `~/bglnx-tracker/constructed_history.db`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use rusqlite::Connection;
use thiserror::Error;

/// Match outcome from the local player's perspective.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchResult {
    Win,
    Loss,
    Tie,
}

impl MatchResult {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Win => "WIN",
            Self::Loss => "LOSS",
            Self::Tie => "TIE",
        }
    }

    #[must_use]
    pub fn from_playstate(playstate: &str) -> Option<Self> {
        match playstate {
            "WON" | "WIN" => Some(Self::Win),
            "LOST" | "LOSS" => Some(Self::Loss),
            "TIED" | "TIE" => Some(Self::Tie),
            _ => None,
        }
    }
}

/// One completed Constructed match ready to store or display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchRecord {
    /// Deterministic key to prevent duplicate recording across catchup/restarts.
    pub match_key: String,
    pub played_at: DateTime<Utc>,
    pub mode: String,
    pub deck_name: String,
    pub deckstring: String,
    pub player_class: String,
    pub opponent_name: String,
    pub opponent_class: String,
    pub opponent_archetype: String,
    pub result: MatchResult,
    pub went_first: bool,
    pub turns: i32,
    pub conceded: bool,
}

/// Win-loss record against a single opponent class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassMatchupStat {
    pub opponent_class: String,
    pub wins: u32,
    pub losses: u32,
    pub ties: u32,
}

impl ClassMatchupStat {
    #[must_use]
    pub fn total(&self) -> u32 {
        self.wins + self.losses + self.ties
    }

    #[must_use]
    pub fn winrate_pct(&self) -> f64 {
        let decided = self.wins + self.losses;
        if decided == 0 {
            0.0
        } else {
            (f64::from(self.wins) / f64::from(decided)) * 100.0
        }
    }
}

/// Aggregated progress and score statistics for the active deck.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeckProgressStats {
    pub deck_name: String,
    pub deckstring: String,
    pub wins: u32,
    pub losses: u32,
    pub ties: u32,
    pub first_wins: u32,
    pub first_losses: u32,
    pub coin_wins: u32,
    pub coin_losses: u32,
    /// Positive = win streak (`+3`), negative = loss streak (`-2`), `0` = none/tie.
    pub streak: i32,
    pub by_opponent_class: Vec<ClassMatchupStat>,
    pub recent_matches: Vec<MatchRecord>,
}

impl DeckProgressStats {
    #[must_use]
    pub fn total(&self) -> u32 {
        self.wins + self.losses + self.ties
    }

    /// Net score (`wins - losses`), matching Hearthstone deck tracker convention.
    #[must_use]
    pub fn net_score(&self) -> i32 {
        self.wins as i32 - self.losses as i32
    }

    #[must_use]
    pub fn winrate_pct(&self) -> f64 {
        let decided = self.wins + self.losses;
        if decided == 0 {
            0.0
        } else {
            (f64::from(self.wins) / f64::from(decided)) * 100.0
        }
    }

    /// Compact one-line summary for the deck panel header (`2-1 (67%) · +1`).
    #[must_use]
    pub fn compact_summary(&self) -> String {
        if self.total() == 0 {
            return "0-0".to_string();
        }
        let streak_s = if self.streak >= 2 {
            format!(" · 🔥{}", self.streak)
        } else if self.streak <= -2 {
            format!(" · ❄{}", -self.streak)
        } else {
            String::new()
        };
        format!(
            "{}-{} ({:.0}%){}",
            self.wins,
            self.losses,
            self.winrate_pct(),
            streak_s
        )
    }
}

/// Summary row for the "all tracked decks" leaderboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeckSummary {
    pub deck_name: String,
    pub deckstring: String,
    pub player_class: String,
    pub wins: u32,
    pub losses: u32,
    pub ties: u32,
    pub last_played_at: String,
}

impl DeckSummary {
    #[must_use]
    pub fn total(&self) -> u32 {
        self.wins + self.losses + self.ties
    }

    #[must_use]
    pub fn net_score(&self) -> i32 {
        self.wins as i32 - self.losses as i32
    }

    #[must_use]
    pub fn winrate_pct(&self) -> f64 {
        let decided = self.wins + self.losses;
        if decided == 0 {
            0.0
        } else {
            (f64::from(self.wins) / f64::from(decided)) * 100.0
        }
    }
}

#[derive(Debug, Error)]
pub enum HistoryStoreError {
    #[error("constructed history store: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

/// Thread-safe SQLite store for Constructed match history and deck winrates.
#[derive(Debug)]
pub struct ConstructedHistoryStore {
    conn: Mutex<Connection>,
}

impl ConstructedHistoryStore {
    /// Default on-disk path (`~/bglnx-tracker/constructed_history.db`).
    #[must_use]
    pub fn default_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
        PathBuf::from(home)
            .join("bglnx-tracker")
            .join("constructed_history.db")
    }

    /// Open (creating parent directory and schema if needed) at `db_path`.
    pub fn open(db_path: &Path) -> Result<Self, HistoryStoreError> {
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
            "CREATE TABLE IF NOT EXISTS constructed_matches (
                id                 INTEGER PRIMARY KEY AUTOINCREMENT,
                match_key          TEXT NOT NULL UNIQUE,
                played_at          TEXT NOT NULL,
                mode               TEXT NOT NULL,
                deck_name          TEXT NOT NULL,
                deckstring         TEXT NOT NULL,
                player_class       TEXT NOT NULL,
                opponent_name      TEXT NOT NULL,
                opponent_class     TEXT NOT NULL,
                opponent_archetype TEXT NOT NULL,
                result             TEXT NOT NULL,
                went_first         INTEGER NOT NULL DEFAULT 1,
                turns              INTEGER NOT NULL DEFAULT 0,
                conceded           INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_cm_deckstring ON constructed_matches (deckstring);
            CREATE INDEX IF NOT EXISTS idx_cm_deck_name ON constructed_matches (deck_name);
            CREATE INDEX IF NOT EXISTS idx_cm_played_at ON constructed_matches (played_at DESC);",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Insert a completed match if its `match_key` has not been recorded yet.
    /// Returns `Ok(true)` if newly inserted, `Ok(false)` if already present.
    pub fn record_match(&self, rec: &MatchRecord) -> Result<bool, HistoryStoreError> {
        let conn = self.conn.lock().expect("history store poisoned");
        let changed = conn.execute(
            "INSERT OR IGNORE INTO constructed_matches (
                match_key, played_at, mode, deck_name, deckstring, player_class,
                opponent_name, opponent_class, opponent_archetype,
                result, went_first, turns, conceded
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            rusqlite::params![
                rec.match_key,
                rec.played_at.to_rfc3339(),
                rec.mode,
                rec.deck_name,
                rec.deckstring,
                rec.player_class,
                rec.opponent_name,
                rec.opponent_class,
                rec.opponent_archetype,
                rec.result.as_str(),
                i32::from(rec.went_first),
                rec.turns,
                i32::from(rec.conceded),
            ],
        )?;
        Ok(changed > 0)
    }

    /// Compute full winrate, score, play/coin splits, streak, and per-class
    /// matchup stats for a deck. Matches by `deckstring` when non-empty, or by
    /// `deck_name` as fallback.
    pub fn stats_for_deck(
        &self,
        deckstring: &str,
        deck_name: &str,
    ) -> Result<DeckProgressStats, HistoryStoreError> {
        let conn = self.conn.lock().expect("history store poisoned");
        let (sql, key) = if !deckstring.trim().is_empty() {
            (
                "SELECT match_key, played_at, mode, deck_name, deckstring, player_class,
                        opponent_name, opponent_class, opponent_archetype,
                        result, went_first, turns, conceded
                 FROM constructed_matches
                 WHERE deckstring = ?1
                 ORDER BY played_at DESC, id DESC",
                deckstring.trim(),
            )
        } else if !deck_name.trim().is_empty() {
            (
                "SELECT match_key, played_at, mode, deck_name, deckstring, player_class,
                        opponent_name, opponent_class, opponent_archetype,
                        result, went_first, turns, conceded
                 FROM constructed_matches
                 WHERE deck_name = ?1
                 ORDER BY played_at DESC, id DESC",
                deck_name.trim(),
            )
        } else {
            return Ok(DeckProgressStats {
                deck_name: deck_name.to_string(),
                deckstring: deckstring.to_string(),
                ..Default::default()
            });
        };

        let mut stmt = conn.prepare_cached(sql)?;
        let mut rows = stmt.query(rusqlite::params![key])?;
        let mut records = Vec::new();
        while let Some(row) = rows.next()? {
            records.push(row_to_record(row)?);
        }

        let mut stats = DeckProgressStats {
            deck_name: if deck_name.is_empty() {
                records
                    .first()
                    .map(|r| r.deck_name.clone())
                    .unwrap_or_default()
            } else {
                deck_name.to_string()
            },
            deckstring: deckstring.to_string(),
            ..Default::default()
        };

        let mut by_class: HashMap<String, ClassMatchupStat> = HashMap::new();
        let mut streak_sign: Option<i32> = None;

        for rec in &records {
            match rec.result {
                MatchResult::Win => {
                    stats.wins += 1;
                    if rec.went_first {
                        stats.first_wins += 1;
                    } else {
                        stats.coin_wins += 1;
                    }
                }
                MatchResult::Loss => {
                    stats.losses += 1;
                    if rec.went_first {
                        stats.first_losses += 1;
                    } else {
                        stats.coin_losses += 1;
                    }
                }
                MatchResult::Tie => {
                    stats.ties += 1;
                }
            }

            // Compute current streak from newest game backwards
            let this_sign = match rec.result {
                MatchResult::Win => 1,
                MatchResult::Loss => -1,
                MatchResult::Tie => 0,
            };
            match streak_sign {
                None => {
                    streak_sign = Some(this_sign);
                    stats.streak = this_sign;
                }
                Some(s) if s != 0 && s == this_sign => {
                    stats.streak += this_sign;
                }
                Some(_) => {
                    streak_sign = Some(0);
                }
            }

            let cls = if rec.opponent_class.is_empty() {
                "Unknown".to_string()
            } else {
                rec.opponent_class.clone()
            };
            let entry = by_class.entry(cls.clone()).or_insert(ClassMatchupStat {
                opponent_class: cls,
                wins: 0,
                losses: 0,
                ties: 0,
            });
            match rec.result {
                MatchResult::Win => entry.wins += 1,
                MatchResult::Loss => entry.losses += 1,
                MatchResult::Tie => entry.ties += 1,
            }
        }

        let mut class_vec: Vec<ClassMatchupStat> = by_class.into_values().collect();
        class_vec.sort_by(|a, b| {
            b.total()
                .cmp(&a.total())
                .then_with(|| a.opponent_class.cmp(&b.opponent_class))
        });
        stats.by_opponent_class = class_vec;
        stats.recent_matches = records.into_iter().take(10).collect();

        Ok(stats)
    }

    /// Return aggregated summaries across all tracked decks, most recently played first.
    pub fn all_deck_summaries(&self) -> Result<Vec<DeckSummary>, HistoryStoreError> {
        let conn = self.conn.lock().expect("history store poisoned");
        let mut stmt = conn.prepare_cached(
            "SELECT
                MAX(deck_name) AS deck_name,
                deckstring,
                MAX(player_class) AS player_class,
                SUM(CASE WHEN result = 'WIN' THEN 1 ELSE 0 END) AS wins,
                SUM(CASE WHEN result = 'LOSS' THEN 1 ELSE 0 END) AS losses,
                SUM(CASE WHEN result = 'TIE' THEN 1 ELSE 0 END) AS ties,
                MAX(played_at) AS last_played_at
             FROM constructed_matches
             GROUP BY CASE WHEN deckstring != '' THEN deckstring ELSE deck_name END
             ORDER BY last_played_at DESC
             LIMIT 25",
        )?;
        let mut rows = stmt.query([])?;
        let mut out = Vec::new();
        while let Some(row) = rows.next()? {
            out.push(DeckSummary {
                deck_name: row.get(0)?,
                deckstring: row.get(1)?,
                player_class: row.get(2)?,
                wins: row.get::<_, i64>(3)?.try_into().unwrap_or(0),
                losses: row.get::<_, i64>(4)?.try_into().unwrap_or(0),
                ties: row.get::<_, i64>(5)?.try_into().unwrap_or(0),
                last_played_at: row.get(6)?,
            });
        }
        Ok(out)
    }
}

fn row_to_record(row: &rusqlite::Row<'_>) -> Result<MatchRecord, HistoryStoreError> {
    let played_at = DateTime::parse_from_rfc3339(&row.get::<_, String>(1)?)
        .map(DateTime::<Utc>::from)
        .unwrap_or_else(|_| Utc::now());
    let res_str: String = row.get(9)?;
    let result = MatchResult::from_playstate(&res_str).unwrap_or(MatchResult::Tie);
    Ok(MatchRecord {
        match_key: row.get(0)?,
        played_at,
        mode: row.get(2)?,
        deck_name: row.get(3)?,
        deckstring: row.get(4)?,
        player_class: row.get(5)?,
        opponent_name: row.get(6)?,
        opponent_class: row.get(7)?,
        opponent_archetype: row.get(8)?,
        result,
        went_first: row.get::<_, i32>(10)? != 0,
        turns: row.get(11)?,
        conceded: row.get::<_, i32>(12)? != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use tempfile::TempDir;

    fn sample_record(
        key: &str,
        deck: &str,
        code: &str,
        opp_cls: &str,
        res: MatchResult,
        went_first: bool,
        offset_mins: i64,
    ) -> MatchRecord {
        MatchRecord {
            match_key: key.to_string(),
            played_at: Utc::now() + Duration::minutes(offset_mins),
            mode: "Standard".to_string(),
            deck_name: deck.to_string(),
            deckstring: code.to_string(),
            player_class: "Rogue".to_string(),
            opponent_name: "Enemy#1234".to_string(),
            opponent_class: opp_cls.to_string(),
            opponent_archetype: String::new(),
            result: res,
            went_first,
            turns: 8,
            conceded: false,
        }
    }

    #[test]
    fn records_deduplicates_and_computes_deck_progress() {
        let dir = TempDir::new().unwrap();
        let store = ConstructedHistoryStore::open(&dir.path().join("hist.db")).unwrap();

        let code = "AAECA_TEST_CODE";
        assert!(
            store
                .record_match(&sample_record("g1", "Cycle Rogue", code, "Mage", MatchResult::Loss, false, 1))
                .unwrap()
        );
        // Duplicate key must be ignored
        assert!(
            !store
                .record_match(&sample_record("g1", "Cycle Rogue", code, "Mage", MatchResult::Loss, false, 1))
                .unwrap()
        );
        assert!(
            store
                .record_match(&sample_record("g2", "Cycle Rogue", code, "Mage", MatchResult::Win, true, 2))
                .unwrap()
        );
        assert!(
            store
                .record_match(&sample_record("g3", "Cycle Rogue", code, "Warrior", MatchResult::Win, false, 3))
                .unwrap()
        );
        assert!(
            store
                .record_match(&sample_record("g4", "Other Deck", "AAECA_OTHER", "Priest", MatchResult::Win, true, 4))
                .unwrap()
        );

        let stats = store.stats_for_deck(code, "Cycle Rogue").unwrap();
        assert_eq!(stats.wins, 2);
        assert_eq!(stats.losses, 1);
        assert_eq!(stats.net_score(), 1);
        assert_eq!(stats.streak, 2);
        assert_eq!(stats.first_wins, 1);
        assert_eq!(stats.coin_wins, 1);
        assert_eq!(stats.coin_losses, 1);
        assert!((stats.winrate_pct() - 66.666).abs() < 0.1);
        assert_eq!(stats.by_opponent_class.len(), 2);
        assert_eq!(stats.by_opponent_class[0].opponent_class, "Mage");
        assert_eq!(stats.by_opponent_class[0].wins, 1);
        assert_eq!(stats.by_opponent_class[0].losses, 1);
        assert!(stats.compact_summary().contains("2-1"));
        assert!(stats.compact_summary().contains("67%"));

        let summaries = store.all_deck_summaries().unwrap();
        assert_eq!(summaries.len(), 2);
        assert_eq!(summaries[0].deck_name, "Other Deck");
        assert_eq!(summaries[1].deck_name, "Cycle Rogue");
    }
}
