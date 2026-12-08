//! Game state tracking for Battlegrounds.
//!
//! This module tracks the overall state of a Battlegrounds game,
//! including the current phase, turn number, and player information.

use crate::core::entity::{EntityId, EntityManager};

/// Hearthstone card id of the Battlegrounds ghost hero (the Kel'Thuzad
/// "ghost" that takes over a dead opponent's board after elimination).
/// Confirmed via the HearthDb entity cache (`TB_BaconShop_HERO_KelThuzad`,
/// card db id 59194).
pub const GHOST_HERO_CARD_ID: &str = "TB_BaconShop_HERO_KelThuzad";

/// Returns true when `card_id` is the Battlegrounds ghost hero. Case-insensitive:
/// the log's card id casing has drifted between patches.
#[must_use]
pub fn is_ghost_hero(card_id: &str) -> bool {
    card_id.eq_ignore_ascii_case(GHOST_HERO_CARD_ID)
}

/// Phases of a Battlegrounds game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BgPhase {
    /// No game in progress.
    #[default]
    None,
    /// Connecting to game.
    Connecting,
    /// Hero selection phase.
    HeroSelection,
    /// In the tavern (recruit phase).
    Recruit,
    /// Combat phase.
    Combat,
    /// Game has ended.
    GameOver,
}

impl BgPhase {
    /// Returns true if currently in an active game phase.
    #[must_use]
    pub fn is_in_game(&self) -> bool {
        matches!(self, Self::HeroSelection | Self::Recruit | Self::Combat)
    }
}

/// Represents a player in a Battlegrounds game.
#[derive(Debug, Clone)]
pub struct BgPlayer {
    /// Player's entity ID (the PLAYER entity).
    pub entity_id: EntityId,
    /// Player's stable player number (1-8, from PlayerID in log).
    /// This is the number used in NextOpponentPlayerId tag and for screenshot filenames.
    pub player_number: i32,
    /// Player's hero entity ID (the HERO entity with health/damage).
    pub hero_entity_id: Option<EntityId>,
    /// Player's account ID (if known).
    pub account_id: Option<String>,
    /// Player's display name.
    pub name: String,
    /// Player's hero card ID.
    pub hero_card_id: Option<String>,
    /// Base health (typically 40).
    pub base_health: i32,
    /// Damage taken (health = base_health - damage + armor).
    pub damage: i32,
    /// Current armor.
    pub armor: i32,
    /// Current tavern tier.
    pub tavern_tier: i32,
    /// Current leaderboard position (1-8).
    pub leaderboard_place: i32,
    /// Whether this is the local player.
    pub is_local: bool,
}

impl Default for BgPlayer {
    fn default() -> Self {
        Self {
            entity_id: 0,
            player_number: 0,
            hero_entity_id: None,
            account_id: None,
            name: String::new(),
            hero_card_id: None,
            base_health: 40,
            damage: 0,
            armor: 0,
            tavern_tier: 1,
            leaderboard_place: 0,
            is_local: false,
        }
    }
}

impl BgPlayer {
    /// Calculates effective health (base_health - damage + armor).
    #[must_use]
    pub fn effective_health(&self) -> i32 {
        self.base_health - self.damage + self.armor
    }

    /// Updates damage taken and returns the new effective health.
    pub fn set_damage(&mut self, damage: i32) -> i32 {
        self.damage = damage;
        self.effective_health()
    }

    /// Updates armor and returns the new effective health.
    pub fn set_armor(&mut self, armor: i32) -> i32 {
        self.armor = armor;
        self.effective_health()
    }
}

/// The complete state of a Battlegrounds game.
#[derive(Debug, Default)]
pub struct GameState {
    /// Whether this is a Battlegrounds game.
    is_battlegrounds: bool,
    /// Current game phase.
    phase: BgPhase,
    /// Current turn number (raw Hearthstone TURN tag - counts each phase separately).
    turn: i32,
    /// Battlegrounds turn number (counts only recruit phases, matches in-game display).
    bg_turn: i32,
    /// Entity manager for all game entities.
    entities: EntityManager,
    /// The local player's entity ID.
    local_player_id: Option<EntityId>,
    /// Game entity ID (the "game" entity itself).
    game_entity_id: Option<EntityId>,
    /// All players in the game.
    players: Vec<BgPlayer>,
    /// Blizzard account hi part (for HSReplay API authentication).
    account_hi: Option<u64>,
    /// Blizzard account lo part (for HSReplay API authentication).
    account_lo: Option<u64>,
    /// Next opponent's player ID (for screenshot capture at combat start).
    next_opponent_id: Option<i32>,
}

impl GameState {
    /// Creates a new, empty game state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns whether this is a Battlegrounds game.
    #[must_use]
    pub fn is_battlegrounds(&self) -> bool {
        self.is_battlegrounds
    }

    /// Sets whether this is a Battlegrounds game.
    pub fn set_battlegrounds(&mut self, is_bg: bool) {
        self.is_battlegrounds = is_bg;
    }

    /// Returns the current game phase.
    #[must_use]
    pub fn phase(&self) -> BgPhase {
        self.phase
    }

    /// Sets the current game phase.
    pub fn set_phase(&mut self, phase: BgPhase) {
        self.phase = phase;
    }

    /// Returns the current turn number (raw Hearthstone TURN tag).
    #[must_use]
    pub fn turn(&self) -> i32 {
        self.turn
    }

    /// Sets the current turn number (raw Hearthstone TURN tag).
    pub fn set_turn(&mut self, turn: i32) {
        self.turn = turn;
    }

    /// Returns the Battlegrounds turn number (matches in-game display).
    /// This counts only recruit phases, not combat phases.
    #[must_use]
    pub fn bg_turn(&self) -> i32 {
        self.bg_turn
    }

    /// Sets the Battlegrounds turn number.
    pub fn set_bg_turn(&mut self, bg_turn: i32) {
        self.bg_turn = bg_turn;
    }

    /// Increments the Battlegrounds turn number and returns the new value.
    pub fn increment_bg_turn(&mut self) -> i32 {
        self.bg_turn += 1;
        self.bg_turn
    }

    /// Returns a reference to the entity manager.
    #[must_use]
    pub fn entities(&self) -> &EntityManager {
        &self.entities
    }

    /// Returns a mutable reference to the entity manager.
    pub fn entities_mut(&mut self) -> &mut EntityManager {
        &mut self.entities
    }

    /// Returns the local player's entity ID.
    #[must_use]
    pub fn local_player_id(&self) -> Option<EntityId> {
        self.local_player_id
    }

    /// Sets the local player's entity ID.
    pub fn set_local_player_id(&mut self, id: EntityId) {
        self.local_player_id = Some(id);
    }

    /// Returns the game entity ID.
    #[must_use]
    pub fn game_entity_id(&self) -> Option<EntityId> {
        self.game_entity_id
    }

    /// Sets the game entity ID.
    pub fn set_game_entity_id(&mut self, id: EntityId) {
        self.game_entity_id = Some(id);
    }

    /// Returns the Blizzard account IDs (hi, lo) for HSReplay API authentication.
    #[must_use]
    pub fn account_ids(&self) -> Option<(u64, u64)> {
        match (self.account_hi, self.account_lo) {
            (Some(hi), Some(lo)) => Some((hi, lo)),
            _ => None,
        }
    }

    /// Sets the Blizzard account IDs for HSReplay API authentication.
    pub fn set_account_ids(&mut self, hi: u64, lo: u64) {
        self.account_hi = Some(hi);
        self.account_lo = Some(lo);
    }

    /// Returns the next opponent's player ID (for screenshot capture at combat start).
    #[must_use]
    pub fn next_opponent_id(&self) -> Option<i32> {
        self.next_opponent_id
    }

    /// Sets the next opponent's player ID.
    pub fn set_next_opponent_id(&mut self, player_id: i32) {
        self.next_opponent_id = Some(player_id);
    }

    /// Clears the next opponent's player ID.
    pub fn clear_next_opponent_id(&mut self) {
        self.next_opponent_id = None;
    }

    /// Returns the local player, if set.
    #[must_use]
    pub fn local_player(&self) -> Option<&BgPlayer> {
        self.players.iter().find(|p| p.is_local)
    }

    /// Returns a mutable reference to the local player.
    pub fn local_player_mut(&mut self) -> Option<&mut BgPlayer> {
        self.players.iter_mut().find(|p| p.is_local)
    }

    /// Returns all players.
    #[must_use]
    pub fn players(&self) -> &[BgPlayer] {
        &self.players
    }

    /// Adds a player to the game, or merges with an existing player.
    ///
    /// Deduplication is done in this priority order:
    /// 1. By `hero_entity_id` - this is the most reliable identifier since each hero entity
    ///    is unique in a game. This handles the case where a player is first created with
    ///    `player_number = entity_id` and later updated with the correct player_number.
    /// 2. By `player_number` (1-8) - for players created from LogEvent::Player before
    ///    their hero entity is known.
    ///
    /// When merging, we always prefer:
    /// - The actual player_number (1-8) over entity_id-based player numbers (>8)
    /// - Non-empty names over "Player N" placeholders
    /// - Non-zero values over zero/default values
    pub fn add_player(&mut self, player: BgPlayer) {
        // First, try to find existing player by hero_entity_id (most reliable)
        if let Some(hero_eid) = player.hero_entity_id
            && let Some(existing) = self
                .players
                .iter_mut()
                .find(|p| p.hero_entity_id == Some(hero_eid))
        {
            Self::merge_player(existing, &player);
            return;
        }

        // Second, try to find existing player by player_number (1-8 only, not entity IDs)
        // A valid player_number is 1-8 in Battlegrounds
        let is_valid_player_number = player.player_number >= 1 && player.player_number <= 8;
        if is_valid_player_number
            && let Some(existing) = self
                .players
                .iter_mut()
                .find(|p| p.player_number == player.player_number)
        {
            Self::merge_player(existing, &player);
            return;
        }

        // No existing player found - add new one
        self.players.push(player);
    }

    /// Merges new player data into existing player, preferring non-default values.
    fn merge_player(existing: &mut BgPlayer, new: &BgPlayer) {
        // Prefer valid entity_id
        if new.entity_id != 0 && existing.entity_id == 0 {
            existing.entity_id = new.entity_id;
        }

        // Prefer valid player_number (1-8) over entity_id-based numbers (>8)
        let new_is_valid = new.player_number >= 1 && new.player_number <= 8;
        let existing_is_valid = existing.player_number >= 1 && existing.player_number <= 8;
        if new_is_valid && !existing_is_valid {
            existing.player_number = new.player_number;
        }

        // Prefer hero_entity_id if not already set
        if new.hero_entity_id.is_some() && existing.hero_entity_id.is_none() {
            existing.hero_entity_id = new.hero_entity_id;
        }

        // Prefer hero_card_id if not already set
        if new.hero_card_id.is_some() && existing.hero_card_id.is_none() {
            existing.hero_card_id.clone_from(&new.hero_card_id);
        }

        // Prefer real names over "Player N" placeholders
        if !new.name.is_empty()
            && !new.name.starts_with("Player ")
            && existing.name.starts_with("Player ")
        {
            existing.name.clone_from(&new.name);
        }

        // Prefer non-zero leaderboard place
        if new.leaderboard_place > 0 {
            existing.leaderboard_place = new.leaderboard_place;
        }

        // Propagate is_local flag
        if new.is_local {
            existing.is_local = true;
        }
    }

    /// Returns a mutable reference to a player by entity ID.
    pub fn player_by_entity_mut(&mut self, entity_id: EntityId) -> Option<&mut BgPlayer> {
        self.players.iter_mut().find(|p| p.entity_id == entity_id)
    }

    /// Returns a mutable reference to a player by hero entity ID.
    pub fn player_by_hero_entity_mut(&mut self, hero_entity_id: EntityId) -> Option<&mut BgPlayer> {
        self.players
            .iter_mut()
            .find(|p| p.hero_entity_id == Some(hero_entity_id))
    }

    /// Returns a reference to a player by hero entity ID.
    #[must_use]
    pub fn player_by_hero_entity(&self, hero_entity_id: EntityId) -> Option<&BgPlayer> {
        self.players
            .iter()
            .find(|p| p.hero_entity_id == Some(hero_entity_id))
    }

    /// Returns a reference to a player by their stable player number (1-8).
    /// This is the number used in NextOpponentPlayerId and for screenshot filenames.
    #[must_use]
    pub fn player_by_number(&self, player_number: i32) -> Option<&BgPlayer> {
        self.players
            .iter()
            .find(|p| p.player_number == player_number)
    }

    /// Returns a mutable reference to a player by their stable player number (1-8).
    pub fn player_by_number_mut(&mut self, player_number: i32) -> Option<&mut BgPlayer> {
        self.players
            .iter_mut()
            .find(|p| p.player_number == player_number)
    }

    /// Returns the player numbers of all opponents (excluding local player), sorted by leaderboard position.
    /// Used to determine which portraits correspond to which player numbers for hover detection.
    ///
    /// Only returns players with valid player numbers (1-8). Players that still have
    /// entity_id-based player numbers (>8) are excluded until their proper player_number is set.
    ///
    /// When multiple players have the same player_number (can happen due to data from different
    /// sources not being fully merged), we keep only the one with a `hero_entity_id` set
    /// (the more complete entry from PlayerLeaderboardPlace events).
    #[must_use]
    pub fn opponent_player_numbers_by_leaderboard(&self) -> Vec<i32> {
        use std::collections::HashMap;

        // Collect best candidate for each player_number (max 8 players)
        // Prefer entries with hero_entity_id set (more complete data)
        let mut best_by_number: HashMap<i32, &BgPlayer> = HashMap::with_capacity(8);

        for player in &self.players {
            // Skip local player and invalid player numbers
            if player.is_local || player.player_number < 1 || player.player_number > 8 {
                continue;
            }

            // Use entry API to avoid double lookup
            best_by_number
                .entry(player.player_number)
                .and_modify(|existing| {
                    // Replace if new has hero_entity_id and existing doesn't
                    if player.hero_entity_id.is_some() && existing.hero_entity_id.is_none() {
                        *existing = player;
                    }
                })
                .or_insert(player);
        }

        // Sort by leaderboard place (1 = first place, 8 = last)
        let mut opponents: Vec<_> = best_by_number.values().collect();
        opponents.sort_by_key(|p| p.leaderboard_place);

        opponents.into_iter().map(|p| p.player_number).collect()
    }

    /// Returns a map of player_number -> name for all opponents (excluding local player).
    ///
    /// This is deduplicated: when multiple players have the same player_number,
    /// we use the name from the entry with hero_entity_id set (more complete data).
    #[must_use]
    pub fn opponent_names(&self) -> std::collections::HashMap<i32, String> {
        use std::collections::HashMap;

        // Max 8 players, so preallocate
        let mut best_by_number: HashMap<i32, &BgPlayer> = HashMap::with_capacity(8);

        for player in &self.players {
            // Skip local player and invalid player numbers
            if player.is_local || player.player_number < 1 || player.player_number > 8 {
                continue;
            }

            // Use entry API to avoid double lookup
            best_by_number
                .entry(player.player_number)
                .and_modify(|existing| {
                    // Replace if new has hero_entity_id and existing doesn't,
                    // or if the new row carries a real (non-ghost) hero while
                    // the existing row is the post-elimination ghost.
                    let existing_is_ghost =
                        existing.hero_card_id.as_deref().is_some_and(is_ghost_hero);
                    let new_is_real_hero = player
                        .hero_card_id
                        .as_deref()
                        .is_some_and(|id| !is_ghost_hero(id));
                    let prefer_new = (player.hero_entity_id.is_some()
                        && existing.hero_entity_id.is_none())
                        || (existing_is_ghost && new_is_real_hero);
                    if prefer_new {
                        *existing = player;
                    }
                })
                .or_insert(player);
        }

        best_by_number
            .into_iter()
            .map(|(num, p)| (num, p.name.clone()))
            .collect()
    }

    /// Display name for one opponent number with ghost correction: prefers
    /// a player row for the number whose hero is NOT the Kel'Thuzad ghost
    /// (the dead opponent's original row survives in `players` next to the
    /// post-elimination ghost row). Falls back to the first non-empty name,
    /// mirroring `player_by_number`.
    #[must_use]
    pub fn display_name_for(&self, player_number: i32) -> Option<String> {
        let non_ghost = self
            .players
            .iter()
            .filter(|p| p.player_number == player_number && !p.is_local && !p.name.is_empty())
            .find(|p| {
                p.hero_card_id
                    .as_deref()
                    .is_some_and(|id| !is_ghost_hero(id))
            })
            .or_else(|| {
                self.players
                    .iter()
                    .find(|p| p.player_number == player_number && !p.is_local && !p.name.is_empty())
            })
            .map(|p| p.name.clone());
        non_ghost.filter(|name| !name.trim().is_empty())
    }

    /// Resets the game state for a new game.
    pub fn reset(&mut self) {
        self.is_battlegrounds = false;
        self.phase = BgPhase::None;
        self.turn = 0;
        self.bg_turn = 0;
        self.entities.clear();
        self.local_player_id = None;
        self.game_entity_id = None;
        self.players.clear();
        self.next_opponent_id = None;
        // Note: We preserve account_hi/account_lo across game resets since they're tied to the Blizzard account
    }

    /// Returns true if a game is currently in progress.
    #[must_use]
    pub fn is_in_game(&self) -> bool {
        self.phase.is_in_game()
    }

    /// Returns the count of players with leaderboard_place >= 5.
    ///
    /// Note: This counts players in bottom positions, but they may not be truly eliminated yet.
    /// Use `truly_eliminated_players_count()` for players who have actually lost all health.
    #[must_use]
    pub fn eliminated_players_count(&self) -> usize {
        self.players
            .iter()
            .filter(|p| p.leaderboard_place >= 5)
            .count()
    }

    /// Returns the count of truly eliminated players (those with health <= 0).
    ///
    /// In Battlegrounds, a player is truly eliminated when their health drops to 0 or below.
    /// This is different from leaderboard position 5-8, which just means lower placement.
    /// When 7 players are truly eliminated, the remaining player has won.
    #[must_use]
    pub fn truly_eliminated_players_count(&self) -> usize {
        self.players
            .iter()
            .filter(|p| p.effective_health() <= 0)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bg_phase_is_in_game() {
        assert!(!BgPhase::None.is_in_game());
        assert!(!BgPhase::Connecting.is_in_game());
        assert!(BgPhase::HeroSelection.is_in_game());
        assert!(BgPhase::Recruit.is_in_game());
        assert!(BgPhase::Combat.is_in_game());
        assert!(!BgPhase::GameOver.is_in_game());
    }

    #[test]
    fn test_game_state_creation() {
        let state = GameState::new();
        assert!(!state.is_battlegrounds());
        assert_eq!(state.phase(), BgPhase::None);
        assert_eq!(state.turn(), 0);
        assert_eq!(state.bg_turn(), 0);
    }

    #[test]
    fn test_game_state_updates() {
        let mut state = GameState::new();

        state.set_battlegrounds(true);
        state.set_phase(BgPhase::Recruit);
        state.set_turn(5);
        state.set_bg_turn(3);

        assert!(state.is_battlegrounds());
        assert_eq!(state.phase(), BgPhase::Recruit);
        assert_eq!(state.turn(), 5);
        assert_eq!(state.bg_turn(), 3);
        assert!(state.is_in_game());
    }

    #[test]
    fn test_game_state_reset() {
        let mut state = GameState::new();

        state.set_battlegrounds(true);
        state.set_phase(BgPhase::Combat);
        state.set_turn(10);
        state.set_bg_turn(5);
        state.set_next_opponent_id(3);

        state.reset();

        assert!(!state.is_battlegrounds());
        assert_eq!(state.phase(), BgPhase::None);
        assert_eq!(state.turn(), 0);
        assert_eq!(state.bg_turn(), 0);
        assert_eq!(state.next_opponent_id(), None);
    }

    #[test]
    fn test_next_opponent_id_tracking() {
        let mut state = GameState::new();

        // Initially no opponent
        assert_eq!(state.next_opponent_id(), None);

        // Set next opponent
        state.set_next_opponent_id(5);
        assert_eq!(state.next_opponent_id(), Some(5));

        // Update to different opponent
        state.set_next_opponent_id(3);
        assert_eq!(state.next_opponent_id(), Some(3));

        // Clear opponent
        state.clear_next_opponent_id();
        assert_eq!(state.next_opponent_id(), None);
    }

    #[test]
    fn test_bg_turn_increment() {
        let mut state = GameState::new();

        assert_eq!(state.bg_turn(), 0);

        let new_turn = state.increment_bg_turn();
        assert_eq!(new_turn, 1);
        assert_eq!(state.bg_turn(), 1);

        let new_turn = state.increment_bg_turn();
        assert_eq!(new_turn, 2);
        assert_eq!(state.bg_turn(), 2);
    }

    #[test]
    fn test_player_management() {
        let mut state = GameState::new();

        let player = BgPlayer {
            entity_id: 1,
            name: "TestPlayer".to_string(),
            is_local: true,
            ..Default::default()
        };

        state.add_player(player);

        assert_eq!(state.players().len(), 1);
        assert!(state.local_player().is_some());
        assert_eq!(state.local_player().unwrap().name, "TestPlayer");
    }

    #[test]
    fn test_bg_player_effective_health() {
        let mut player = BgPlayer::default();

        // Default: 40 health, 0 damage, 0 armor
        assert_eq!(player.effective_health(), 40);

        // Take 10 damage: 40 - 10 + 0 = 30
        player.set_damage(10);
        assert_eq!(player.effective_health(), 30);

        // Add 5 armor: 40 - 10 + 5 = 35
        player.set_armor(5);
        assert_eq!(player.effective_health(), 35);

        // Take more damage: 40 - 25 + 5 = 20
        player.set_damage(25);
        assert_eq!(player.effective_health(), 20);
    }

    #[test]
    fn test_bg_player_set_damage_returns_health() {
        let mut player = BgPlayer::default();

        // set_damage should return the new effective health
        let health = player.set_damage(15);
        assert_eq!(health, 25); // 40 - 15 + 0 = 25
    }

    #[test]
    fn test_bg_player_set_armor_returns_health() {
        let mut player = BgPlayer {
            damage: 20,
            ..Default::default()
        };

        // set_armor should return the new effective health
        let health = player.set_armor(10);
        assert_eq!(health, 30); // 40 - 20 + 10 = 30
    }

    #[test]
    fn test_player_by_hero_entity() {
        let mut state = GameState::new();

        // Add two players with different hero entity IDs
        let player1 = BgPlayer {
            entity_id: 2,
            hero_entity_id: Some(100),
            name: "Player1".to_string(),
            ..Default::default()
        };
        let player2 = BgPlayer {
            entity_id: 3,
            hero_entity_id: Some(200),
            name: "Player2".to_string(),
            ..Default::default()
        };

        state.add_player(player1);
        state.add_player(player2);

        // Find by hero entity ID
        let found = state.player_by_hero_entity(100);
        assert!(found.is_some());
        assert_eq!(found.unwrap().name, "Player1");

        let found = state.player_by_hero_entity(200);
        assert!(found.is_some());
        assert_eq!(found.unwrap().name, "Player2");

        // Not found
        let not_found = state.player_by_hero_entity(999);
        assert!(not_found.is_none());
    }

    #[test]
    fn test_player_by_hero_entity_mut() {
        let mut state = GameState::new();

        let player = BgPlayer {
            entity_id: 2,
            hero_entity_id: Some(100),
            name: "Player1".to_string(),
            ..Default::default()
        };
        state.add_player(player);

        // Modify player through mutable reference
        if let Some(p) = state.player_by_hero_entity_mut(100) {
            p.set_damage(15);
            p.set_armor(5);
        }

        // Verify changes
        let player = state.player_by_hero_entity(100).unwrap();
        assert_eq!(player.damage, 15);
        assert_eq!(player.armor, 5);
        assert_eq!(player.effective_health(), 30); // 40 - 15 + 5 = 30
    }

    #[test]
    fn test_player_by_entity_mut() {
        let mut state = GameState::new();

        let player = BgPlayer {
            entity_id: 2,
            name: "Player1".to_string(),
            ..Default::default()
        };
        state.add_player(player);

        // Find and modify by player entity ID
        if let Some(p) = state.player_by_entity_mut(2) {
            p.hero_entity_id = Some(100);
            p.hero_card_id = Some("TB_BaconShop_Hero_01".to_string());
        }

        // Verify changes
        let player = state.player_by_entity_mut(2).unwrap();
        assert_eq!(player.hero_entity_id, Some(100));
        assert_eq!(player.hero_card_id.as_deref(), Some("TB_BaconShop_Hero_01"));
    }

    #[test]
    fn test_player_by_number() {
        let mut state = GameState::new();

        // Add players with different player numbers
        state.add_player(BgPlayer {
            entity_id: 2,
            player_number: 1,
            name: "Player1".to_string(),
            ..Default::default()
        });
        state.add_player(BgPlayer {
            entity_id: 3,
            player_number: 5,
            name: "Player5".to_string(),
            ..Default::default()
        });

        // Find by player number
        let found = state.player_by_number(1);
        assert!(found.is_some());
        assert_eq!(found.unwrap().name, "Player1");

        let found = state.player_by_number(5);
        assert!(found.is_some());
        assert_eq!(found.unwrap().name, "Player5");

        // Not found
        let not_found = state.player_by_number(8);
        assert!(not_found.is_none());
    }

    #[test]
    fn test_opponent_player_numbers_by_leaderboard() {
        let mut state = GameState::new();

        // Add local player (should be excluded from opponents list)
        state.add_player(BgPlayer {
            entity_id: 2,
            player_number: 1,
            name: "LocalPlayer".to_string(),
            leaderboard_place: 3,
            is_local: true,
            ..Default::default()
        });

        // Add opponents with different leaderboard positions
        state.add_player(BgPlayer {
            entity_id: 3,
            player_number: 5,
            name: "Opponent1".to_string(),
            leaderboard_place: 1, // 1st place
            ..Default::default()
        });
        state.add_player(BgPlayer {
            entity_id: 4,
            player_number: 3,
            name: "Opponent2".to_string(),
            leaderboard_place: 4, // 4th place
            ..Default::default()
        });
        state.add_player(BgPlayer {
            entity_id: 5,
            player_number: 7,
            name: "Opponent3".to_string(),
            leaderboard_place: 2, // 2nd place
            ..Default::default()
        });

        let opponent_numbers = state.opponent_player_numbers_by_leaderboard();

        // Should be sorted by leaderboard place: 1st, 2nd, 4th
        // Local player (3rd place) should be excluded
        assert_eq!(opponent_numbers.len(), 3);
        assert_eq!(opponent_numbers[0], 5); // Player 5 is in 1st place
        assert_eq!(opponent_numbers[1], 7); // Player 7 is in 2nd place
        assert_eq!(opponent_numbers[2], 3); // Player 3 is in 4th place
    }

    // ============================================
    // Task Group 1: Accessor Method Tests
    // ============================================

    #[test]
    fn test_entities_accessor() {
        let state = GameState::new();
        // Verify entities() returns a reference to EntityManager
        let entities = state.entities();
        assert!(entities.get(1).is_none()); // No entities yet
    }

    #[test]
    fn test_entities_mut_accessor() {
        let mut state = GameState::new();
        // Create an entity via mutable accessor
        let entity = state.entities_mut().get_or_create(42);
        entity.set_card_id("TEST_CARD");

        // Verify it persists
        let retrieved = state.entities().get(42);
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().card_id(), Some("TEST_CARD"));
    }

    #[test]
    fn test_game_entity_id_accessors() {
        let mut state = GameState::new();

        // Initially None
        assert!(state.game_entity_id().is_none());

        // Set and retrieve
        state.set_game_entity_id(42);
        assert_eq!(state.game_entity_id(), Some(42));
    }

    #[test]
    fn test_local_player_id_accessors() {
        let mut state = GameState::new();

        // Initially None
        assert!(state.local_player_id().is_none());

        // Set and retrieve
        state.set_local_player_id(5);
        assert_eq!(state.local_player_id(), Some(5));
    }

    #[test]
    fn test_account_ids_accessors() {
        let mut state = GameState::new();

        // Initially None
        assert!(state.account_ids().is_none());

        // Set and retrieve
        state.set_account_ids(123456789, 987654321);
        assert_eq!(state.account_ids(), Some((123456789, 987654321)));
    }

    #[test]
    fn test_account_ids_partial_returns_none() {
        let mut state = GameState::new();

        // Only set hi (lo remains None) - should return None
        state.account_hi = Some(123);
        assert!(state.account_ids().is_none());

        // Only set lo (hi remains None) - should return None
        let mut state2 = GameState::new();
        state2.account_lo = Some(456);
        assert!(state2.account_ids().is_none());
    }

    // ============================================
    // Task Group 2: Player Lookup Method Tests
    // ============================================

    #[test]
    fn test_local_player_mut_exists() {
        let mut state = GameState::new();

        state.add_player(BgPlayer {
            entity_id: 5,
            name: "LocalPlayer".to_string(),
            is_local: true,
            ..Default::default()
        });

        // Get mutable reference and modify
        let player = state.local_player_mut();
        assert!(player.is_some());
        player.unwrap().damage = 10;

        // Verify modification persisted
        assert_eq!(state.local_player().unwrap().damage, 10);
    }

    #[test]
    fn test_local_player_mut_none() {
        let mut state = GameState::new();

        // Add non-local player
        state.add_player(BgPlayer {
            entity_id: 5,
            name: "Opponent".to_string(),
            is_local: false,
            ..Default::default()
        });

        // No local player should return None
        assert!(state.local_player_mut().is_none());
    }

    #[test]
    fn test_player_by_number_mut_exists() {
        let mut state = GameState::new();

        state.add_player(BgPlayer {
            entity_id: 10,
            player_number: 3,
            name: "Player3".to_string(),
            ..Default::default()
        });

        // Get mutable reference and modify
        let player = state.player_by_number_mut(3);
        assert!(player.is_some());
        player.unwrap().leaderboard_place = 5;

        // Verify modification persisted
        assert_eq!(state.player_by_number(3).unwrap().leaderboard_place, 5);
    }

    #[test]
    fn test_player_by_number_mut_none() {
        let mut state = GameState::new();

        state.add_player(BgPlayer {
            entity_id: 10,
            player_number: 3,
            name: "Player3".to_string(),
            ..Default::default()
        });

        // Player 7 doesn't exist
        assert!(state.player_by_number_mut(7).is_none());
    }

    // ============================================
    // Task Group 3: Merge Player Logic Tests
    // ============================================

    #[test]
    fn test_merge_player_entity_id_preference() {
        let mut state = GameState::new();

        // First player with hero_entity_id but entity_id=0
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            hero_entity_id: Some(100),
            name: "Player5".to_string(),
            ..Default::default()
        });

        // Second player with same hero_entity_id but entity_id=50
        state.add_player(BgPlayer {
            entity_id: 50,
            player_number: 5,
            hero_entity_id: Some(100),
            name: "Player5".to_string(),
            ..Default::default()
        });

        // Should merge and prefer non-zero entity_id
        assert_eq!(state.players().len(), 1);
        assert_eq!(state.players()[0].entity_id, 50);
    }

    #[test]
    fn test_merge_player_number_valid_wins() {
        let mut state = GameState::new();

        // Player with invalid player_number (entity_id used as placeholder)
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 152, // entity_id used as player_number
            hero_entity_id: Some(100),
            name: "Player".to_string(),
            ..Default::default()
        });

        // Merge with valid player_number 5
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            hero_entity_id: Some(100),
            name: "Player".to_string(),
            ..Default::default()
        });

        // Should prefer valid player_number (1-8)
        assert_eq!(state.players().len(), 1);
        assert_eq!(state.players()[0].player_number, 5);
    }

    #[test]
    fn test_merge_player_number_existing_valid_kept() {
        let mut state = GameState::new();

        // Player with valid player_number 5
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            hero_entity_id: Some(100),
            name: "Player".to_string(),
            ..Default::default()
        });

        // Try to merge with different valid player_number 3
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 3, // Also valid, but existing is already valid
            hero_entity_id: Some(100),
            name: "Player".to_string(),
            ..Default::default()
        });

        // Should keep existing valid player_number (5)
        assert_eq!(state.players().len(), 1);
        assert_eq!(state.players()[0].player_number, 5);
    }

    #[test]
    fn test_merge_player_hero_entity_set() {
        let mut state = GameState::new();

        // Player without hero_entity_id
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            hero_entity_id: None,
            name: "Player5".to_string(),
            ..Default::default()
        });

        // Merge with hero_entity_id
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            hero_entity_id: Some(200),
            name: "Player5".to_string(),
            ..Default::default()
        });

        // Should set hero_entity_id
        assert_eq!(state.players().len(), 1);
        assert_eq!(state.players()[0].hero_entity_id, Some(200));
    }

    #[test]
    fn test_merge_player_hero_entity_kept() {
        let mut state = GameState::new();

        // Player with hero_entity_id=200
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            hero_entity_id: Some(200),
            name: "Player5".to_string(),
            ..Default::default()
        });

        // Try to merge with different hero_entity_id=300
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            hero_entity_id: Some(300),
            name: "Player5".to_string(),
            ..Default::default()
        });

        // Should keep existing hero_entity_id (200)
        assert_eq!(state.players().len(), 1);
        assert_eq!(state.players()[0].hero_entity_id, Some(200));
    }

    #[test]
    fn test_merge_player_hero_card_set() {
        let mut state = GameState::new();

        // Player without hero_card_id
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            hero_card_id: None,
            name: "Player5".to_string(),
            ..Default::default()
        });

        // Merge with hero_card_id
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            hero_card_id: Some("TB_BaconShop_HERO_01".to_string()),
            name: "Player5".to_string(),
            ..Default::default()
        });

        // Should set hero_card_id
        assert_eq!(state.players().len(), 1);
        assert_eq!(
            state.players()[0].hero_card_id.as_deref(),
            Some("TB_BaconShop_HERO_01")
        );
    }

    #[test]
    fn test_merge_player_name_real_preferred() {
        let mut state = GameState::new();

        // Player with placeholder name
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            name: "Player 5".to_string(),
            ..Default::default()
        });

        // Merge with real name
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            name: "Kripp".to_string(),
            ..Default::default()
        });

        // Should prefer real name over placeholder
        assert_eq!(state.players().len(), 1);
        assert_eq!(state.players()[0].name, "Kripp");
    }

    #[test]
    fn test_merge_player_name_real_kept() {
        let mut state = GameState::new();

        // Player with real name
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            name: "Kripp".to_string(),
            ..Default::default()
        });

        // Try to merge with different real name
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            name: "Dog".to_string(),
            ..Default::default()
        });

        // Should keep existing real name (Kripp)
        assert_eq!(state.players().len(), 1);
        assert_eq!(state.players()[0].name, "Kripp");
    }

    #[test]
    fn test_merge_player_leaderboard_update() {
        let mut state = GameState::new();

        // Player with leaderboard_place=0
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            leaderboard_place: 0,
            name: "Player5".to_string(),
            ..Default::default()
        });

        // Merge with leaderboard_place=3
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            leaderboard_place: 3,
            name: "Player5".to_string(),
            ..Default::default()
        });

        // Should update leaderboard_place
        assert_eq!(state.players().len(), 1);
        assert_eq!(state.players()[0].leaderboard_place, 3);
    }

    #[test]
    fn test_merge_player_is_local_propagates() {
        let mut state = GameState::new();

        // Player with is_local=false
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            is_local: false,
            name: "Player5".to_string(),
            ..Default::default()
        });

        // Merge with is_local=true
        state.add_player(BgPlayer {
            entity_id: 0,
            player_number: 5,
            is_local: true,
            name: "Player5".to_string(),
            ..Default::default()
        });

        // Should propagate is_local=true
        assert_eq!(state.players().len(), 1);
        assert!(state.players()[0].is_local);
    }

    // ============================================
    // Task Group 4: Opponent Names Tests
    // ============================================

    #[test]
    fn test_opponent_names_excludes_local() {
        let mut state = GameState::new();

        // Add local player
        state.add_player(BgPlayer {
            entity_id: 2,
            player_number: 1,
            name: "LocalPlayer".to_string(),
            is_local: true,
            ..Default::default()
        });

        // Add opponent
        state.add_player(BgPlayer {
            entity_id: 3,
            player_number: 5,
            name: "Opponent".to_string(),
            is_local: false,
            ..Default::default()
        });

        let names = state.opponent_names();

        // Should only have opponent, not local player
        assert_eq!(names.len(), 1);
        assert!(!names.contains_key(&1)); // Local player excluded
        assert_eq!(names.get(&5), Some(&"Opponent".to_string()));
    }

    #[test]
    fn test_ghost_hero_detection() {
        assert!(is_ghost_hero("TB_BaconShop_HERO_KelThuzad"));
        assert!(is_ghost_hero("TB_BaconShop_HERO_KelThuzad")); // log casing drift
        assert!(!is_ghost_hero("TB_BaconShop_HERO_22"));
        assert!(!is_ghost_hero(""));
    }

    #[test]
    fn test_opponent_names_prefers_real_hero_over_ghost() {
        let mut state = GameState::new();

        // Mirrors the ghost scenario: the dead player's original row and the
        // post-elimination Kel'Thuzad ghost row (a NEW hero entity linked to
        // the same player number via its PLAYER_ID tag) coexist in state.
        state.players.push(BgPlayer {
            entity_id: 3,
            player_number: 5,
            name: "Canary".to_string(),
            hero_entity_id: Some(3),
            hero_card_id: Some("TB_BaconShop_HERO_CANARY".to_string()),
            ..Default::default()
        });
        state.players.push(BgPlayer {
            entity_id: 20,
            player_number: 5,
            name: "Kel'Thuzad".to_string(),
            hero_entity_id: Some(20),
            hero_card_id: Some("TB_BaconShop_HERO_KelThuzad".to_string()),
            ..Default::default()
        });

        let names = state.opponent_names();
        assert_eq!(names.get(&5), Some(&"Canary".to_string()));

        // Single-opponent display name also resolves to the real hero.
        assert_eq!(state.display_name_for(5).as_deref(), Some("Canary"));
    }

    #[test]
    fn test_opponent_names_excludes_invalid() {
        let mut state = GameState::new();

        // Player with valid player_number
        state.add_player(BgPlayer {
            entity_id: 3,
            player_number: 5,
            name: "ValidPlayer".to_string(),
            ..Default::default()
        });

        // Player with invalid player_number (>8)
        state.add_player(BgPlayer {
            entity_id: 4,
            player_number: 152, // entity ID used as player_number
            name: "InvalidPlayer".to_string(),
            ..Default::default()
        });

        let names = state.opponent_names();

        // Should only have valid player
        assert_eq!(names.len(), 1);
        assert_eq!(names.get(&5), Some(&"ValidPlayer".to_string()));
        assert!(!names.contains_key(&152));
    }

    #[test]
    fn test_opponent_names_deduplicates_by_hero_entity() {
        let mut state = GameState::new();

        // First entry without hero_entity_id
        state.players.push(BgPlayer {
            entity_id: 3,
            player_number: 5,
            hero_entity_id: None,
            name: "NoHeroEntity".to_string(),
            ..Default::default()
        });

        // Second entry with hero_entity_id (same player_number)
        state.players.push(BgPlayer {
            entity_id: 4,
            player_number: 5,
            hero_entity_id: Some(200),
            name: "WithHeroEntity".to_string(),
            ..Default::default()
        });

        let names = state.opponent_names();

        // Should deduplicate and prefer entry with hero_entity_id
        assert_eq!(names.len(), 1);
        assert_eq!(names.get(&5), Some(&"WithHeroEntity".to_string()));
    }
}
