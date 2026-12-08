//! Log-derived opponent board snapshots.
//!
//! Captured once per combat start from the *same* `battle_input` value the
//! combat-odds simulator consumes (see [`crate::services::sim_mapper`]), so
//! the memory can never diverge from what the simulator actually simulated.
//!
//! Layers:
//! - [`BoardSnapshot`]: typed snapshot data (serde for JSON persistence).
//! - [`OpponentBoards`]: in-memory per-player memory (`Arc`-shareable, the
//!   UI queries it in a later step). SQLite write failures degrade to
//!   in-memory only — the feature must never depend on the database.
//! - [`store::OpponentBoardStore`]: SQLite persistence (`opponent_boards`
//!   table) for post-game review.

pub mod snapshot;
pub mod store;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use tracing::{debug, warn};

pub use snapshot::{BoardSnapshot, MinionSnapshot, is_ghost_hero};
pub use store::OpponentBoardStore;

/// Resolved display hero for a player number: the snapshot's hero unless the
/// snapshot was captured after elimination (the Kel'Thuzad "ghost" that the
/// game stages on a dead player's board), in which case the hero from the
/// last snapshot seen while the player was still alive. `is_ghost` keeps the
/// ghost fact explicit so the header can badge it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeroDisplay {
    /// Hero card id to render (real hero when a pre-elimination snapshot
    /// exists, the ghost card id otherwise).
    pub hero_card_id: String,
    /// True when the player is currently playing as the ghost.
    pub is_ghost: bool,
}

/// Resolve the display hero for a snapshot, using the per-game history
/// (oldest first) to step back past the post-elimination captures.
///
/// Returns the snapshot's own hero untouched when it is not the ghost.
#[must_use]
pub fn resolve_hero_display(current: &BoardSnapshot, history: &[BoardSnapshot]) -> HeroDisplay {
    if !is_ghost_hero(&current.hero_card_id) {
        return HeroDisplay {
            hero_card_id: current.hero_card_id.clone(),
            is_ghost: false,
        };
    }

    // Dead player: the last history entry whose hero is NOT the ghost is the
    // last board seen while alive. History includes the current snapshot
    // (SQLite write-through), so simply scan backwards.
    let alive_hero = history
        .iter()
        .rev()
        .find(|snap| !is_ghost_hero(&snap.hero_card_id))
        .map(|snap| snap.hero_card_id.clone())
        .unwrap_or_else(|| current.hero_card_id.clone());

    HeroDisplay {
        hero_card_id: alive_hero,
        is_ghost: true,
    }
}

/// Record the opponent side of a successful battle input into memory.
///
/// Shared by both capture points (combat start and the pending-simulation
/// retry dispatch) so every successfully simulated combat also updates the
/// opponent memory. Missing fields (should not happen on dispatch-ready
/// inputs) are logged, never guessed.
pub fn record_opponent_board(
    service: &OpponentBoards,
    battle_input: &serde_json::Value,
    game_id: &str,
    player_number: i32,
    turn: u32,
) {
    match BoardSnapshot::from_battle_input(battle_input, game_id, player_number, turn) {
        Some(snapshot) => service.record(snapshot),
        None => debug!(
            "Opponent board snapshot not extractable vs player {player_number} (turn {turn})"
        ),
    }
}

/// In-memory opponent board memory keyed by player number, with SQLite
/// write-through.
///
/// Locking: a single `Mutex` guard, held only for the duration of each
/// method (never across awaits), consistent with the repo's other
/// `Arc<Mutex<…>>` services.
pub struct OpponentBoards {
    memory: Mutex<HashMap<i32, BoardSnapshot>>,
    store: Option<OpponentBoardStore>,
}

impl OpponentBoards {
    /// Create the service. `store` may be `None` when SQLite is unavailable
    /// — the service then works in-memory only.
    pub fn new(store: Option<OpponentBoardStore>) -> Self {
        Self {
            memory: Mutex::new(HashMap::new()),
            store,
        }
    }

    /// Open (or create) the SQLite store at `db_path` and wrap the service
    /// in an `Arc` for sharing with the UI. DB-open failures degrade to
    /// in-memory operation with a warning.
    pub fn open_shared(db_path: &Path) -> Arc<Self> {
        match OpponentBoardStore::open(db_path) {
            Ok(store) => Arc::new(Self::new(Some(store))),
            Err(e) => {
                warn!("Opponent board store unavailable ({e}); continuing in-memory only");
                Arc::new(Self::new(None))
            }
        }
    }

    /// Clear per-game memory at the start of a new game (hearthlinux's
    /// `OpponentMemory.reset()` model: last-seen-wins within one game).
    pub fn new_game(&self) {
        self.memory
            .lock()
            .expect("opponent boards poisoned")
            .clear();
    }

    /// Store a snapshot: always into memory, best-effort into SQLite.
    pub fn record(&self, snapshot: BoardSnapshot) {
        if let Some(store) = &self.store
            && let Err(e) = store.insert(&snapshot)
        {
            // In-memory fallback: the popup must not depend on the DB.
            warn!(
                "Failed to persist opponent board for player {} (turn {}): {e}",
                snapshot.player_number, snapshot.turn
            );
        }
        self.memory
            .lock()
            .expect("opponent boards poisoned")
            .insert(snapshot.player_number, snapshot);
    }

    /// Latest snapshot seen for a player number this game.
    pub fn current_snapshot(&self, player_number: i32) -> Option<BoardSnapshot> {
        self.memory
            .lock()
            .expect("opponent boards poisoned")
            .get(&player_number)
            .cloned()
    }

    /// Full per-game history for a player number (oldest first). Reads from
    /// SQLite; empty when no store is available.
    pub fn history(&self, game_id: &str, player_number: i32) -> Vec<BoardSnapshot> {
        let Some(store) = &self.store else {
            return Vec::new();
        };
        store
            .history_for_game(game_id, player_number)
            .unwrap_or_else(|e| {
                warn!("Failed to read opponent board history for game {game_id}: {e}");
                Vec::new()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::game_state::{BgPhase, BgPlayer};
    use crate::core::game_tag::GameTag;
    use crate::services::sim_mapper::build_battle_input;

    /// Same fixture as sim_mapper's tests: local player 1 vs opponent 5.
    fn fixture() -> crate::core::game_state::GameState {
        let mut state = crate::core::game_state::GameState::new();
        state.set_battlegrounds(true);
        state.set_phase(BgPhase::Recruit);
        state.set_bg_turn(7);

        state.add_player(BgPlayer {
            entity_id: 2,
            player_number: 1,
            is_local: true,
            hero_entity_id: Some(10),
            hero_card_id: Some("TB_BaconShop_HERO_11".into()),
            base_health: 40,
            damage: 5,
            armor: 7,
            tavern_tier: 3,
            name: "LocalTester".into(),
            ..Default::default()
        });
        state.add_player(BgPlayer {
            entity_id: 3,
            player_number: 5,
            is_local: false,
            hero_entity_id: Some(20),
            hero_card_id: Some("TB_BaconShop_HERO_22".into()),
            base_health: 40,
            damage: 0,
            armor: 0,
            tavern_tier: 2,
            name: "OpponentTest".into(),
            ..Default::default()
        });

        let entities = state.entities_mut();
        for (id, controller) in [(10, 2), (20, 3)] {
            let hero = entities.get_or_create(id);
            hero.set_card_id("HERO_CARD");
            hero.set_tag(GameTag::Zone, 1);
            hero.set_tag(GameTag::Controller, controller);
        }
        let m = entities.get_or_create(200);
        m.set_card_id("BG_MINION_C");
        m.set_tag(GameTag::CardId, 4);
        m.set_tag(GameTag::Zone, 1);
        m.set_tag(GameTag::ZonePosition, 1);
        m.set_tag(GameTag::Controller, 3);
        m.set_tag(GameTag::Atk, 1);
        m.set_tag(GameTag::Health, 7);
        m.set_tag(GameTag::Reborn, 1);
        m.set_tag(GameTag::Taunt, 1);
        state
    }

    #[test]
    fn snapshot_capture_from_mapper_output() {
        let state = fixture();
        let input = build_battle_input(&state, Some(5)).expect("mapper");
        let snapshot = BoardSnapshot::from_battle_input(&input, "game-1", 5, 7).expect("snapshot");

        assert_eq!(snapshot.player_number, 5);
        assert_eq!(snapshot.hero_card_id, "TB_BaconShop_HERO_22");
        assert_eq!(snapshot.hp_left, 40);
        assert_eq!(snapshot.turn, 7);
        assert_eq!(snapshot.minions.len(), 1);
        let m = &snapshot.minions[0];
        assert_eq!(m.card_id, "BG_MINION_C");
        assert_eq!((m.attack, m.health), (1, 7));
        assert!(m.taunt && m.reborn);
        assert!(!m.divine_shield && !m.poisonous);
        assert_eq!(m.board_position, 0);
    }

    #[test]
    fn resolve_hero_display_passthrough_for_real_hero() {
        let state = fixture();
        let input = build_battle_input(&state, Some(5)).expect("mapper");
        let snapshot = BoardSnapshot::from_battle_input(&input, "game-1", 5, 7).expect("snapshot");

        let display = resolve_hero_display(&snapshot, &[]);
        assert_eq!(display.hero_card_id, "TB_BaconShop_HERO_22");
        assert!(!display.is_ghost);
    }

    #[test]
    fn resolve_hero_display_steps_past_ghost() {
        let state = fixture();
        let input = build_battle_input(&state, Some(5)).expect("mapper");
        let alive = BoardSnapshot::from_battle_input(&input, "game-1", 5, 7).expect("snapshot");
        let mut ghost = alive.clone();
        ghost.hero_card_id = "TB_BaconShop_HERO_KelThuzad".to_owned();
        ghost.turn = 11;

        let history = vec![alive, ghost];
        let display = resolve_hero_display(&history[1], &history);
        assert_eq!(display.hero_card_id, "TB_BaconShop_HERO_22");
        assert!(display.is_ghost, "dead player still badges as ghost");
    }

    #[test]
    fn resolve_hero_display_falls_back_to_ghost_when_no_history() {
        let state = fixture();
        let input = build_battle_input(&state, Some(5)).expect("mapper");
        let mut ghost = BoardSnapshot::from_battle_input(&input, "game-1", 5, 7).expect("snapshot");
        ghost.hero_card_id = "TB_BaconShop_HERO_KelThuzad".to_owned();

        let display = resolve_hero_display(&ghost, &[]);
        assert_eq!(display.hero_card_id, "TB_BaconShop_HERO_KelThuzad");
        assert!(display.is_ghost);
    }

    #[test]
    fn memory_overwrites_and_resets() {
        let boards = OpponentBoards::new(None);

        let state = fixture();
        let input = build_battle_input(&state, Some(5)).expect("mapper");
        record_opponent_board(&boards, &input, "game-1", 5, 7);
        record_opponent_board(&boards, &input, "game-1", 5, 9);

        let latest = boards.current_snapshot(5).expect("memory");
        assert_eq!(latest.turn, 9, "last seen wins");
        assert_eq!(latest.game_id, "game-1");

        boards.new_game();
        assert!(boards.current_snapshot(5).is_none(), "reset on new game");
        assert!(boards.current_snapshot(6).is_none(), "unknown player");
    }
}
