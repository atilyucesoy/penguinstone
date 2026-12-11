//! Game Controller - Core game state processing.
//!
//! This module extracts game logic from the UI layer, providing a clean separation
//! of concerns. The `GameController` owns the `GameState` and processes `LogEvent`s,
//! returning UI-neutral `StateChange` events.
//!
//! # Architecture
//!
//! ```text
//! LogParser → LogEvent → GameController::process_event() → Vec<StateChange>
//!                               ↓
//!                         main.rs adapter → UiMessage sends
//! ```
//!
//! # Benefits
//!
//! - **Testable**: Game logic can be unit tested without GTK4 dependencies
//! - **Portable**: StateChange enum is UI-framework agnostic
//! - **Focused**: Single responsibility for game state management

use std::collections::HashMap;
use std::time::{Duration, Instant};

use tracing::{debug, info, warn};

use crate::core::entity::{Entity, EntityId};
use crate::core::game_state::{BgPhase, BgPlayer, GameState};
use crate::core::game_tag::GameTag;
use crate::services::log_parser::{
    BlockEvent, EntityEvent, HeroChoice, LifecycleEvent, LogEvent, PlayerEvent,
};

/// UI-neutral state changes emitted by the game controller.
///
/// Each variant represents a state transition that the UI layer may need to react to.
/// The adapter in main.rs maps these to `UiMessage` variants.
#[derive(Debug, Clone, PartialEq)]
pub enum StateChange {
    /// A new game has been detected.
    GameStarted,

    /// The game has ended with an optional final placement (1-8).
    GameEnded {
        /// Final placement (1 = winner, 5-8 = eliminated)
        placement: Option<i32>,
        /// Hero card ID played in this game (for session tracking)
        hero_card_id: Option<String>,
        /// Game duration in seconds (for session tracking)
        duration_secs: Option<u64>,
    },

    /// The Battlegrounds turn number has advanced.
    TurnAdvanced(u32),

    /// Hero selection phase has begun.
    HeroSelectionStarted,

    /// Recruit/shop phase has begun.
    RecruitStarted,

    /// Combat phase has begun.
    CombatStarted {
        /// The next opponent's player ID (for screenshot capture)
        next_opponent_id: Option<i32>,
        /// Emitted while replaying catch-up history: main.rs captures only
        /// the opponent-board snapshot (no simulation, no UI combat flip).
        is_catchup: bool,
    },

    /// The player stopped watching the combat: the `PowerTaskList` stream's
    /// `BOARD_VISUAL_STATE` flipped back to the shop. Separate from
    /// `RecruitStarted` (the GameState stream's server-side phase flip, seen
    /// ~1.3 s after combat start) so the odds panel keeps its live styling
    /// as long as the client still shows combat animations.
    WatchedCombatEnded,

    /// A mid-combat board-affecting tag change passed the rerun gate
    /// (watched-combat window open, debounced, under cap, feature enabled).
    /// The dispatcher rebuilds the sim input from the CURRENT state and
    /// dispatches it as a NEW sidecar job; the odds panel updates in place
    /// and ignores superseded results.
    OddsRerun {
        /// Player number of the next opponent (rerun dispatch uses it to
        /// rebuild the battle input).
        opponent_id: i32,
        /// Battlegrounds turn the combat belongs to.
        turn: u32,
    },

    /// Heroes are available for selection.
    HeroChoicesAvailable {
        /// The hero choices offered to the player
        choices: Vec<HeroChoice>,
    },

    /// A hero choice slot was rerolled in-place via a Battlegrounds reroll token.
    HeroRerolled {
        /// Entity ID of the rerolled hero slot
        entity_id: EntityId,
        /// New hero Card ID
        card_id: String,
    },

    /// A hero has been selected.
    HeroSelected {
        /// Entity ID of the selected hero
        entity_id: u32,
        /// Card ID of the selected hero
        card_id: String,
    },

    /// The opponent list has been updated (leaderboard changed).
    OpponentListUpdated {
        /// Player numbers in leaderboard order (1-8), excluding local player
        player_numbers: Vec<i32>,
        /// Player names keyed by player number
        player_names: HashMap<i32, String>,
    },

    /// The local player has been identified.
    LocalPlayerIdentified {
        /// Entity ID of the local player
        entity_id: i32,
        /// Blizzard account hi part
        account_hi: u64,
        /// Blizzard account lo part  
        account_lo: u64,
    },

    /// A player's health has changed (damage or armor).
    PlayerHealthChanged {
        /// Player number (1-8)
        player_number: i32,
        /// New effective health
        health: i32,
    },
}

/// Core game state processor.
///
/// Owns the `GameState` and processes `LogEvent`s, returning UI-neutral
/// `StateChange` events. This decouples game logic from the UI layer.
pub struct GameController {
    state: GameState,

    /// Whether we're in catchup mode (processing historical events).
    /// Some state changes are suppressed during catchup.
    is_catchup: bool,

    /// When the current game started (for calculating game duration).
    game_started_at: Option<Instant>,

    /// Whether the odds panel's UI combat window is open: it opens at
    /// `CombatStarted` and closes at the `PowerTaskList` stream's flip back
    /// to the shop. GameState stays the phase authority for everything else.
    ui_combat_open: bool,

    /// Battle tag (e.g. `moandip#2455`) → player id, from
    /// `GameState.DebugPrintGame()` announcements. Used to resolve the
    /// battle-tag-named `TAG_CHANGE` lines that carry player-entity counters.
    battle_tags: std::collections::HashMap<String, i32>,

    /// Feature switch for mid-combat odds re-simulation (ACC2). Default ON;
    /// set from the app config ("easy to disable" requirement).
    mid_combat_reruns: bool,
    /// When the watched combat window opened (non-catchup combat start).
    /// `None` outside a watched combat — the sole rerun-window gate.
    combat_started_at: Option<Instant>,
    /// When the last rerun trigger fired in the current combat (debounce
    /// clock; never `None` while `combat_started_at` is set).
    last_rerun_at: Option<Instant>,
    /// Rerun triggers already emitted in the current combat (hard cap).
    reruns_this_combat: u32,
    /// Authoritative PLAYSTATE game-end already emitted for the current game
    /// (prevents PowerTaskList replay from emitting a duplicate GameEnded).
    playstate_ended: bool,
}

/// Hearthstone `CARDTYPE` value for hero entities.
const CARDTYPE_HERO: i32 = 3;

/// No more than one mid-combat re-simulation in this window (debounce).
/// A re-sim runs ≈0.5–0.8 s wall on the sidecar; 2 s batches the combat
/// during its bursty tag streams while leaving ~4 s of headroom for four
/// reruns inside a typical watched fight.
const MIN_RERUN_INTERVAL: Duration = Duration::from_secs(2);

/// Hard cap of mid-combat re-simulations per watched combat.
const MAX_RERUNS_PER_COMBAT: u32 = 4;

impl GameController {
    /// Creates a new game controller.
    ///
    /// # Arguments
    ///
    /// * `is_catchup` - Whether to start in catchup mode (suppresses some events)
    #[must_use]
    pub fn new(is_catchup: bool) -> Self {
        Self {
            state: GameState::new(),
            is_catchup,
            game_started_at: None,
            ui_combat_open: false,
            battle_tags: std::collections::HashMap::new(),
            mid_combat_reruns: true,
            combat_started_at: None,
            last_rerun_at: None,
            reruns_this_combat: 0,
            playstate_ended: false,
        }
    }

    /// Enable/disable mid-combat odds re-simulation (ACC2 config switch).
    /// Disabling mid-combat does not affect the once-per-combat start sim.
    pub fn set_mid_combat_reruns(&mut self, enabled: bool) {
        self.mid_combat_reruns = enabled;
    }

    /// The local player's BattleTag ("name#1234"), from the `PlayerName=`
    /// lines; the player's own name field holds placeholders/hero names.
    #[must_use]
    pub fn local_battle_tag(&self) -> Option<&str> {
        let me = self.state.local_player()?.player_number;
        self.battle_tags
            .iter()
            .find(|(_, id)| **id == me)
            .map(|(name, _)| name.as_str())
    }

    /// Returns an immutable reference to the game state.
    #[must_use]
    pub fn state(&self) -> &GameState {
        &self.state
    }

    /// Returns a mutable reference to the game state.
    ///
    /// Use sparingly - prefer `process_event()` for state mutations.
    pub fn state_mut(&mut self) -> &mut GameState {
        &mut self.state
    }

    /// Sets the catchup mode.
    ///
    /// When catchup is true, certain state changes (GameStarted, CombatStarted,
    /// GameEnded) are suppressed since they represent historical events.
    pub fn set_catchup(&mut self, is_catchup: bool) {
        self.is_catchup = is_catchup;
    }

    /// Returns whether the controller is in catchup mode.
    #[must_use]
    pub fn is_catchup(&self) -> bool {
        self.is_catchup
    }

    /// Returns the hero card ID and game duration for session tracking.
    fn get_game_result_data(&self) -> (Option<String>, Option<u64>) {
        let hero_card_id = self
            .state
            .local_player()
            .and_then(|p| p.hero_card_id.clone());

        let duration_secs = self.game_started_at.map(|start| start.elapsed().as_secs());

        (hero_card_id, duration_secs)
    }

    /// Processes a log event and returns UI-neutral state changes.
    ///
    /// # Arguments
    ///
    /// * `event` - The log event to process
    /// * `hero_name_resolver` - Optional callback to resolve hero card IDs to display names
    ///
    /// # Returns
    ///
    /// A vector of state changes that the UI layer should react to.
    pub fn process_event<F>(
        &mut self,
        event: LogEvent,
        hero_name_resolver: Option<&F>,
    ) -> Vec<StateChange>
    where
        F: Fn(&str) -> Option<String>,
    {
        match event {
            // Lifecycle events
            LogEvent::Lifecycle(LifecycleEvent::CreateGame { game_entity_id }) => {
                self.handle_create_game(game_entity_id)
            }
            LogEvent::Lifecycle(LifecycleEvent::GameEntity { entity_id, tags }) => {
                self.handle_game_entity(entity_id, tags)
            }

            // Entity events
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id,
                tag,
                value,
            }) => {
                if tag == GameTag::BoardVisualState {
                    self.state
                        .entities_mut()
                        .get_or_create(entity_id)
                        .set_tag(GameTag::BoardVisualState, value);
                    return self.handle_board_visual_state(value, false);
                }
                self.handle_tag_change(entity_id, tag, value, hero_name_resolver)
            }
            LogEvent::Entity(EntityEvent::TagChangeNamed { name, tag, value }) => {
                self.handle_named_tag_change(name, tag, value, hero_name_resolver)
            }
            LogEvent::Entity(EntityEvent::BoardVisualStateTag {
                value,
                power_task_list,
            }) => {
                self.state
                    .entities_mut()
                    .get_or_create(1)
                    .set_tag(GameTag::BoardVisualState, value);
                self.handle_board_visual_state(value, power_task_list)
            }

            LogEvent::Entity(EntityEvent::Full {
                entity_id,
                card_id,
                tags,
            }) => self.handle_full_entity(entity_id, card_id, tags, hero_name_resolver),

            LogEvent::Entity(EntityEvent::Show {
                entity_id,
                card_id,
                tags,
            }) => self.handle_show_entity(entity_id, card_id, tags),

            // Player events
            LogEvent::Player(PlayerEvent::Player {
                entity_id,
                player_id,
                name,
                account_hi,
                account_lo,
            }) => self.handle_player(entity_id, player_id, name, account_hi, account_lo),

            LogEvent::Player(PlayerEvent::BattleTag { player_id, name }) => {
                self.battle_tags.insert(name, player_id);
                vec![]
            }

            LogEvent::Player(PlayerEvent::HeroChoicesAvailable { choices }) => {
                self.handle_hero_choices_available(choices)
            }

            LogEvent::Player(PlayerEvent::HeroSelected { entity_id, card_id }) => {
                self.handle_hero_selected(entity_id, card_id)
            }

            // Block events (reserved for future use)
            LogEvent::Block(BlockEvent::Start { .. }) | LogEvent::Block(BlockEvent::End) => {
                vec![]
            }

            LogEvent::Unknown(_) => {
                // Unknown events are ignored
                vec![]
            }
        }
    }

    // =========================================================================
    // Event Handlers
    // =========================================================================

    fn handle_create_game(&mut self, game_entity_id: EntityId) -> Vec<StateChange> {
        info!("=== NEW GAME STARTED (entity_id={}) ===", game_entity_id);
        info!(
            "Before reset: phase={:?}, bg_turn={}",
            self.state.phase(),
            self.state.bg_turn()
        );

        self.state.reset();
        self.state.set_game_entity_id(game_entity_id);
        self.playstate_ended = false;

        // Record game start time for duration tracking
        self.game_started_at = Some(Instant::now());

        info!(
            "After reset: phase={:?}, bg_turn={}",
            self.state.phase(),
            self.state.bg_turn()
        );

        // Only emit GameStarted in real-time mode
        if !self.is_catchup {
            vec![StateChange::GameStarted]
        } else {
            debug!("Skipping GameStarted notification during catchup");
            vec![]
        }
    }

    fn handle_tag_change<F>(
        &mut self,
        entity_id: EntityId,
        tag: GameTag,
        value: i32,
        hero_name_resolver: Option<&F>,
    ) -> Vec<StateChange>
    where
        F: Fn(&str) -> Option<String>,
    {
        // Debug logging for important tags
        match &tag {
            GameTag::Turn
            | GameTag::Step
            | GameTag::CurrentPlayer
            | GameTag::BoardVisualState
            | GameTag::Damage
            | GameTag::Armor
            | GameTag::PlayerLeaderboardPlace
            | GameTag::NextOpponentPlayerId
            | GameTag::PlayerId
            | GameTag::PlayState => {
                info!("[TAG] entity={} {:?}={}", entity_id, tag, value);
            }
            GameTag::Unknown(name) => {
                // Unknown tag names are preserved (distinct per name) and now
                // logged so newly appearing tags can be identified in logs.
                debug!("[TAG] entity={} Unknown({})={}", entity_id, name, value);
            }
            _ => {}
        }

        // Handle specific tags
        let mut changes = match &tag {
            GameTag::Turn => self.handle_turn_tag(value),
            GameTag::Step => self.handle_step_tag(value),
            GameTag::CurrentPlayer => {
                debug!(
                    "CurrentPlayer={} for entity {} (phase: {:?}, bg_turn: {})",
                    value,
                    entity_id,
                    self.state.phase(),
                    self.state.bg_turn()
                );
                vec![]
            }
            GameTag::BoardVisualState => self.handle_board_visual_state(value, false),
            GameTag::PlayerLeaderboardPlace => {
                self.handle_leaderboard_place(entity_id, value, hero_name_resolver)
            }
            GameTag::NextOpponentPlayerId => self.handle_next_opponent(value),
            GameTag::PlayerId => self.handle_player_id_tag(entity_id, value, hero_name_resolver),
            GameTag::Damage => self.handle_damage_tag(entity_id, value),
            GameTag::Armor => self.handle_armor_tag(entity_id, value),
            GameTag::PlayState => self.handle_playstate_tag(entity_id, value),
            GameTag::PlayerTechLevel => self.handle_tech_level_tag(entity_id, value),
            _ => vec![],
        };

        // ACC2: a meaningful board-affecting tag change inside the watched
        // combat window may schedule a debounced mid-combat re-simulation.
        // Checked BEFORE the tag is consumed by set_tag (the trigger inspects
        // the tag KIND, not its value) — avoids a clone on every tag change.
        let mut rerun = self.consider_rerun_trigger(entity_id, &tag);
        changes.append(&mut rerun);

        // Update entity tag (after handlers, which mutably borrow self.state)
        let entity = self.state.entities_mut().get_or_create(entity_id);
        entity.set_tag(tag, value);

        changes
    }

    /// Evaluate a just-applied tag change as a potential mid-combat rerun
    /// trigger (ACC2).
    ///
    /// All gates must pass:
    /// - mid-combat reruns enabled (config switch)
    /// - inside the watched-combat window (`combat_started_at` set) — and
    ///   NOT during catch-up (catch-up never sets the window)
    /// - the tag plausibly affects the fight: damage/attack/health changes
    ///   or a summon/despawn (ZONE) on either side's board, plus stat-
    ///   carrying enchantment updates on those same tags
    /// - the entity is a minion or enchantment controlled by a combat
    ///   participant, not a hero/player entity
    /// - debounce: >= 2 s since combat start AND since the last trigger
    /// - hard cap: < 4 triggers in this combat
    fn consider_rerun_trigger(&mut self, entity_id: EntityId, tag: &GameTag) -> Vec<StateChange> {
        // Trivial gates first (cheap, none allocate).
        if !self.mid_combat_reruns || self.combat_started_at.is_none() {
            return vec![];
        }
        if !matches!(
            tag,
            GameTag::Damage | GameTag::Atk | GameTag::Health | GameTag::Zone
        ) {
            return vec![];
        }
        let now = Instant::now();
        if now.duration_since(self.combat_started_at.expect("checked set")) < MIN_RERUN_INTERVAL {
            return vec![];
        }
        if self
            .last_rerun_at
            .is_some_and(|last| now.duration_since(last) < MIN_RERUN_INTERVAL)
        {
            return vec![];
        }
        if self.reruns_this_combat >= MAX_RERUNS_PER_COMBAT {
            return vec![];
        }
        if !self.is_combat_entity(entity_id) {
            debug!(
                "Rerun trigger suppressed: entity {} is not a combat-side minion/enchantment",
                entity_id
            );
            return vec![];
        }

        self.last_rerun_at = Some(now);
        self.reruns_this_combat += 1;
        let opponent_id = self.state.next_opponent_id().unwrap_or(0);
        let turn = u32::try_from(self.state.bg_turn()).unwrap_or(0);
        info!(
            "Odds rerun trigger {} (tag {tag:?} on entity {entity_id}, turn {turn})",
            self.reruns_this_combat
        );
        vec![StateChange::OddsRerun { opponent_id, turn }]
    }

    /// Whether `entity_id` is a board minion or attached enchantment in the
    /// watched combat's participant scope (either side's controller), and
    /// not a hero or player entity (hero damage alone does not re-model an
    /// already-stats-fixed fight).
    fn is_combat_entity(&self, entity_id: EntityId) -> bool {
        let Some(entity) = self.state.entities().get(entity_id) else {
            return false;
        };
        let Some(controller) = entity.controller() else {
            return false;
        };
        // Board-affecting kinds only: minions (4) and enchantments (6).
        let card_type = entity.get_tag(GameTag::CardId);
        if !matches!(card_type, Some(4) | Some(6)) {
            return false;
        }
        // Hero/player entities of either combat participant never trigger a
        // rerun (hero damage cannot re-model the already-resolved fight).
        let local_controller = self.state.local_player().map(|p| p.entity_id).unwrap_or(0);
        let mut reserved: Vec<i32> = Vec::new();
        if let Some(p) = self.state.local_player() {
            reserved.push(p.entity_id);
            if let Some(h) = p.hero_entity_id {
                reserved.push(h);
            }
        }
        let Some(opponent_id) = self.state.next_opponent_id() else {
            return false;
        };
        let Some(opp) = self.state.player_by_number(opponent_id) else {
            return false;
        };
        reserved.push(opp.entity_id);
        if let Some(h) = opp.hero_entity_id {
            reserved.push(h);
        }
        let opp_controller = opp
            .hero_entity_id
            .and_then(|id| self.state.entities().get(id))
            .and_then(Entity::controller);
        // The entity must belong to one of the two participants: the local
        // controller, or the controller of the opponent's board (resolved
        // via the opponent's hero entity).
        if controller != local_controller && Some(controller) != opp_controller {
            return false;
        }
        !reserved.contains(&entity_id)
    }

    /// Resolve a battle-tag-named `TAG_CHANGE` (e.g.
    /// `TAG_CHANGE Entity=moandip#2455 tag=4212 value=1`) to its player
    /// entity and apply it as an ordinary tag change.
    ///
    /// Player-entity counters (gold spent, pirates summoned, spells cast,
    /// trinket script data ...) arrive ONLY in this named form; without the
    /// battle-tag registry they were silently dropped. Unresolvable names
    /// (registry entry not yet seen, or player not yet registered) are
    /// dropped with a debug log.
    fn handle_named_tag_change<F>(
        &mut self,
        name: String,
        tag: GameTag,
        value: i32,
        hero_name_resolver: Option<&F>,
    ) -> Vec<StateChange>
    where
        F: Fn(&str) -> Option<String>,
    {
        let Some(player_id) = self.battle_tags.get(&name).copied() else {
            debug!("[TAG] named change for unresolved battle tag {name}: {tag:?}={value}");
            return vec![];
        };
        let Some(player) = self.state.player_by_number(player_id) else {
            debug!("[TAG] named change for unknown player id {player_id} ({name})");
            return vec![];
        };
        let entity_id = player.entity_id;
        self.handle_tag_change(entity_id, tag, value, hero_name_resolver)
    }

    /// Handle PLAYER_TECH_LEVEL tag changes by populating `BgPlayer.tavern_tier`.
    ///
    /// The tag arrives on the Player entity (entity_id 2 or 3), keyed by that
    /// entity's id on `BgPlayer`.
    fn handle_tech_level_tag(&mut self, entity_id: EntityId, value: i32) -> Vec<StateChange> {
        if let Some(player) = self.state.player_by_entity_mut(entity_id) {
            if player.tavern_tier != value {
                player.tavern_tier = value;
                info!("{} tavern tier set to {}", player.name, player.tavern_tier);
            }
        } else {
            debug!(
                "PLAYER_TECH_LEVEL={} for unknown player entity {} (kept on entity tag map)",
                value, entity_id
            );
        }
        vec![]
    }

    fn handle_turn_tag(&mut self, value: i32) -> Vec<StateChange> {
        // Only update if turn actually changed
        if value != self.state.turn() {
            self.state.set_turn(value);
            debug!("Raw turn tag: {}", value);
        }
        vec![]
    }

    fn handle_step_tag(&mut self, value: i32) -> Vec<StateChange> {
        info!(
            "Step={} (current phase: {:?}, turn: {}, bg_turn: {})",
            value,
            self.state.phase(),
            self.state.turn(),
            self.state.bg_turn()
        );

        // Step 1 = BEGIN_MULLIGAN (hero selection in BG)
        if value == 1 && self.state.phase() == BgPhase::None {
            self.state.set_phase(BgPhase::HeroSelection);
            self.state.set_bg_turn(1);
            info!("Phase: Hero Selection (Turn 1 begins)");

            vec![
                StateChange::HeroSelectionStarted,
                StateChange::TurnAdvanced(1),
            ]
        } else {
            vec![]
        }
    }

    fn handle_board_visual_state(&mut self, value: i32, power_task_list: bool) -> Vec<StateChange> {
        let mut changes = vec![];

        // UI combat window close: the PowerTaskList stream flipping back to
        // the shop means the player stopped watching the combat (client-side
        // animation queue finished). This is the odds panel's flip-back point,
        // independent of the GameState phase flip above.
        if power_task_list && value == 1 && self.ui_combat_open {
            self.ui_combat_open = false;
            // The rerun window is exactly the watched-combat window: no more
            // triggers once the player is back watching the shop.
            self.combat_started_at = None;
            self.last_rerun_at = None;
            self.reruns_this_combat = 0;
            debug!(
                "Watched combat ended (PowerTaskList flip, phase: {:?})",
                self.state.phase()
            );
            changes.push(StateChange::WatchedCombatEnded);
        }

        // `PowerTaskList.DebugPrintPower()` is the client animation stream and
        // replays `BOARD_VISUAL_STATE` several seconds after `GameState` has
        // already resolved combat and transitioned back to Recruit. Never let it
        // trigger a duplicate `CombatStarted` or double-advance `bg_turn`.
        if power_task_list {
            return changes;
        }

        if value == 2 && self.state.phase() != BgPhase::Combat {
            // Entering combat phase
            self.state.set_phase(BgPhase::Combat);
            info!("Phase: Combat (Turn {})", self.state.bg_turn());

            // Open the odds panel's UI combat window (live only; catch-up
            // replays history and must not touch panel timing).
            if !self.is_catchup {
                self.ui_combat_open = true;
                // Arm the mid-combat rerun scheduler (debounce clock starts
                // at combat start so the opening tag flood cannot fire an
                // immediate rerun on top of the combat-start sim).
                self.combat_started_at = Some(Instant::now());
                self.last_rerun_at = None;
                self.reruns_this_combat = 0;
            }

            // Only emit in real-time mode (for simulation dispatch / UI)
            if !self.is_catchup {
                changes.push(StateChange::CombatStarted {
                    next_opponent_id: self.state.next_opponent_id(),
                    is_catchup: false,
                });
            } else {
                // Catch-up must not run sims, but the opponent's board at
                // each historical combat is still snapshot-worthy for the
                // hover popup (last-seen model).
                changes.push(StateChange::CombatStarted {
                    next_opponent_id: self.state.next_opponent_id(),
                    is_catchup: true,
                });
            }
        } else if value == 1 && self.state.phase() == BgPhase::Combat {
            // Combat ended, returning to recruit = increment turn
            let bg_turn = self.state.increment_bg_turn();
            self.state.set_phase(BgPhase::Recruit);
            info!("Phase: Recruit (Turn {})", bg_turn);

            let ui_turn = u32::try_from(bg_turn).unwrap_or(0);
            changes.push(StateChange::TurnAdvanced(ui_turn));
            changes.push(StateChange::RecruitStarted);
        } else if value == 1 && self.state.phase() == BgPhase::HeroSelection {
            // First recruit phase after hero selection
            self.state.set_phase(BgPhase::Recruit);
            info!(
                "Phase: Recruit (Turn {}) - first shop",
                self.state.bg_turn()
            );
            changes.push(StateChange::RecruitStarted);
        } else if value == 1 && self.state.phase() == BgPhase::GameOver && !self.playstate_ended {
            // Recovery from false positive game end detection (non-PLAYSTATE only)
            warn!("Recovering from GameOver state - game is still active!");
            self.state.set_phase(BgPhase::Recruit);
            info!(
                "Phase: Recruit (Turn {}) - recovered from GameOver",
                self.state.bg_turn()
            );

            if !self.is_catchup {
                changes.push(StateChange::GameStarted);
            }
            changes.push(StateChange::RecruitStarted);
        }

        changes
    }

    fn handle_leaderboard_place<F>(
        &mut self,
        entity_id: EntityId,
        value: i32,
        hero_name_resolver: Option<&F>,
    ) -> Vec<StateChange>
    where
        F: Fn(&str) -> Option<String>,
    {
        let mut changes = vec![];

        // Try to find existing player by hero entity
        if let Some(player) = self.state.player_by_hero_entity_mut(entity_id) {
            let old_place = player.leaderboard_place;
            player.leaderboard_place = value;

            if old_place != value {
                debug!(
                    "Player {} ({}) leaderboard position: {} -> {}",
                    player.player_number, player.name, old_place, value
                );
            }
        } else {
            // Create placeholder player for this hero entity
            let player_number = entity_id;

            let hero_card_id = self
                .state
                .entities()
                .get(entity_id)
                .and_then(|e| e.card_id())
                .map(String::from);

            let hero_name = hero_card_id
                .as_ref()
                .and_then(|card_id| hero_name_resolver.and_then(|resolver| resolver(card_id)))
                .or_else(|| hero_card_id.clone())
                .unwrap_or_else(|| format!("Player {}", entity_id));

            debug!(
                "Creating player for hero entity {} ({}) with leaderboard position {}",
                entity_id, hero_name, value
            );

            let player = BgPlayer {
                entity_id: 0,
                player_number,
                hero_entity_id: Some(entity_id),
                hero_card_id,
                name: hero_name,
                leaderboard_place: value,
                ..Default::default()
            };
            self.state.add_player(player);
        }

        // Game end detection for local player
        // Note: We DON'T end the game based on leaderboard position alone.
        // Leaderboard positions 5-8 just mean lower placement, not elimination.
        // The game ends when the local player's health drops to 0 or below,
        // which is detected in handle_damage_tag, not here.
        //
        // Win detection: A player has won when they're in 1st place AND 7 other
        // players have been truly eliminated (health <= 0). This is tracked by
        // counting players with effective_health <= 0, not leaderboard position.
        let is_local_player_hero =
            self.state.local_player().and_then(|p| p.hero_entity_id) == Some(entity_id);

        let game_in_progress =
            self.state.phase() == BgPhase::Recruit || self.state.phase() == BgPhase::Combat;
        let past_early_game = self.state.bg_turn() >= 5;

        // Count players who have been truly eliminated (health <= 0)
        let eliminated_count = self.state.truly_eliminated_players_count();

        // Player has WON when they're in 1st place AND 7 other players have been eliminated.
        // Just being in 1st place mid-game doesn't mean the game is over.
        let is_winner = value == 1 && past_early_game && eliminated_count >= 7;

        if !self.is_catchup && is_local_player_hero && game_in_progress && is_winner {
            info!(
                "You won! Final placement: {} (turn {}, eliminated: {})",
                value,
                self.state.bg_turn(),
                eliminated_count
            );
            self.state.set_phase(BgPhase::GameOver);
            let (hero_card_id, duration_secs) = self.get_game_result_data();
            changes.push(StateChange::GameEnded {
                placement: Some(value),
                hero_card_id,
                duration_secs,
            });
        }

        // Send opponent list update if we have enough opponents
        let opponents_with_positions: Vec<_> = self
            .state
            .players()
            .iter()
            .filter(|p| !p.is_local && p.leaderboard_place > 0)
            .collect();

        debug!(
            "Leaderboard update: {} opponents with positions (total players: {})",
            opponents_with_positions.len(),
            self.state.players().len()
        );

        if opponents_with_positions.len() >= 2 {
            let player_names = self.state.opponent_names();
            let player_numbers = self.state.opponent_player_numbers_by_leaderboard();

            info!(
                "Sending OpponentListUpdated: {} opponents in leaderboard order",
                player_numbers.len()
            );

            changes.push(StateChange::OpponentListUpdated {
                player_numbers,
                player_names,
            });
        }

        changes
    }

    fn handle_next_opponent(&mut self, value: i32) -> Vec<StateChange> {
        if value > 0 {
            self.state.set_next_opponent_id(value);
            info!("Next opponent player ID: {}", value);
        } else {
            self.state.clear_next_opponent_id();
        }
        vec![]
    }

    fn handle_player_id_tag<F>(
        &mut self,
        entity_id: EntityId,
        value: i32,
        hero_name_resolver: Option<&F>,
    ) -> Vec<StateChange>
    where
        F: Fn(&str) -> Option<String>,
    {
        // PLAYER_ID tag maps hero entity to actual player number (1-8)
        if value > 0
            && value <= 8
            && let Some(player) = self.state.player_by_hero_entity_mut(entity_id)
        {
            let old_number = player.player_number;
            if old_number != value {
                info!(
                    "Fixing player_number for {} (hero_entity={}): {} -> {}",
                    player.name, entity_id, old_number, value
                );
                player.player_number = value;
            }

            // Also fix name if it's still a placeholder
            if player.name.starts_with("Player ")
                && let Some(hero_card_id) = player.hero_card_id.clone()
                && let Some(hero_name) = hero_name_resolver.and_then(|r| r(&hero_card_id))
            {
                info!(
                    "Updated player name: {} -> {} (via PLAYER_ID tag)",
                    player.name, hero_name
                );
                player.name = hero_name;
            }
        }
        vec![]
    }

    fn handle_damage_tag(&mut self, entity_id: EntityId, value: i32) -> Vec<StateChange> {
        let mut changes = Vec::new();

        // First, check if this is the local player's hero before mutably borrowing
        let is_local_player =
            self.state.local_player().and_then(|p| p.hero_entity_id) == Some(entity_id);

        let game_in_progress =
            self.state.phase() == BgPhase::Recruit || self.state.phase() == BgPhase::Combat;

        if let Some(player) = self.state.player_by_hero_entity_mut(entity_id) {
            let new_health = player.set_damage(value);
            info!(
                "{} took damage: {} (health: {})",
                player.name, value, new_health
            );

            let player_number = player.player_number;
            let leaderboard_place = player.leaderboard_place;

            changes.push(StateChange::PlayerHealthChanged {
                player_number,
                health: new_health,
            });

            // Check if local player was eliminated (health <= 0)
            if is_local_player && game_in_progress && !self.is_catchup && new_health <= 0 {
                // Get the leaderboard place for the final placement
                let placement = if leaderboard_place > 0 {
                    leaderboard_place
                } else {
                    8 // Default to 8th if position unknown
                };

                info!(
                    "You were eliminated! Final placement: {} (turn {}, health: {})",
                    placement,
                    self.state.bg_turn(),
                    new_health
                );
                self.state.set_phase(BgPhase::GameOver);
                let (hero_card_id, duration_secs) = self.get_game_result_data();
                changes.push(StateChange::GameEnded {
                    placement: Some(placement),
                    hero_card_id,
                    duration_secs,
                });
            }
        }

        changes
    }

    fn handle_armor_tag(&mut self, entity_id: EntityId, value: i32) -> Vec<StateChange> {
        if let Some(player) = self.state.player_by_hero_entity_mut(entity_id) {
            let new_health = player.set_armor(value);
            info!(
                "{} armor changed: {} (health: {})",
                player.name, value, new_health
            );

            vec![StateChange::PlayerHealthChanged {
                player_number: player.player_number,
                health: new_health,
            }]
        } else {
            vec![]
        }
    }

    /// Handle PLAYSTATE tag changes - the authoritative signal for game end.
    ///
    /// PlayState values:
    /// - 1 = PLAYING
    /// - 2 = LOSING  
    /// - 4 = WON
    /// - 5 = LOST
    /// - 6 = TIED
    /// - 7 = DISCONNECTED
    /// - 8 = CONCEDED
    ///
    /// When local player's PLAYSTATE becomes WON (4) or LOST (5), the game has ended.
    fn handle_playstate_tag(&mut self, entity_id: EntityId, value: i32) -> Vec<StateChange> {
        // PLAYSTATE is set on the Player entity (entity_id 2 or 3), not hero entity
        // Check if this entity_id matches a known player's entity_id
        let is_local_player = self
            .state
            .local_player()
            .map(|p| p.entity_id == entity_id)
            .unwrap_or(false);

        if !is_local_player {
            // Not our player, ignore
            return vec![];
        }

        // WON=4, LOST=5, TIED=6, CONCEDED=8 all end the game
        let game_ending_states = [4, 5, 6, 8];
        if !game_ending_states.contains(&value) {
            return vec![];
        }

        // Skip during catchup mode
        if self.is_catchup {
            debug!("Skipping PlayState game end during catchup");
            return vec![];
        }

        // Don't re-trigger if already ended via PLAYSTATE or already in GameOver
        if self.playstate_ended || self.state.phase() == BgPhase::GameOver {
            debug!("Already in GameOver phase, ignoring PlayState change");
            return vec![];
        }

        // Get the local player's placement:
        // PLAYSTATE=4 (WON) is ALWAYS 1st place regardless of stale leaderboard_place.
        let placement = self.state.local_player().map(|p| {
            if value == 4 {
                1 // WON = 1st place unconditionally
            } else if p.leaderboard_place > 0 {
                p.leaderboard_place
            } else {
                8 // Default to 8th if unknown
            }
        });

        let state_name = match value {
            4 => "WON",
            5 => "LOST",
            6 => "TIED",
            8 => "CONCEDED",
            _ => "UNKNOWN",
        };

        info!(
            "=== GAME ENDED via PLAYSTATE={} ({}) - Final placement: {:?} (turn {}) ===",
            value,
            state_name,
            placement,
            self.state.bg_turn()
        );

        self.playstate_ended = true;
        self.state.set_phase(BgPhase::GameOver);
        let (hero_card_id, duration_secs) = self.get_game_result_data();

        vec![StateChange::GameEnded {
            placement,
            hero_card_id,
            duration_secs,
        }]
    }

    fn handle_full_entity<F>(
        &mut self,
        entity_id: EntityId,
        card_id: Option<String>,
        tags: Vec<(GameTag, i32)>,
        hero_name_resolver: Option<&F>,
    ) -> Vec<StateChange>
    where
        F: Fn(&str) -> Option<String>,
    {
        // Check for Battlegrounds indicator
        let card_type = tags
            .iter()
            .find(|(tag, _)| *tag == GameTag::CardId)
            .map(|(_, v)| *v);
        // is_bg_hero: a Battlegrounds HERO entity — the CARDTYPE tag must
        // actually say HERO (3). Hero powers (e.g. `BG22_HERO_007p`, a
        // `BG…HERO…` name containing "HERO") used to pass the old string
        // heuristic and got linked as the player's hero entity.
        let is_bg_hero = card_type == Some(CARDTYPE_HERO)
            && card_id
                .as_ref()
                .map(|cid| {
                    (cid.starts_with("TB_BaconShop_HERO") || cid.starts_with("BG"))
                        && cid.contains("HERO")
                })
                .unwrap_or(false);

        let is_bg_card = card_id
            .as_ref()
            .map(|cid| {
                cid.contains("BaconShop") || cid.contains("TB_BaconShop") || cid.starts_with("BG")
            })
            .unwrap_or(false);

        if is_bg_card && !self.state.is_battlegrounds() {
            self.state.set_battlegrounds(true);
            info!("Detected Battlegrounds game");
        }

        // Extract relevant tags
        let controller = tags
            .iter()
            .find(|(tag, _)| *tag == GameTag::Controller)
            .map(|(_, value)| *value);

        let zone = tags
            .iter()
            .find(|(tag, _)| *tag == GameTag::Zone)
            .map(|(_, value)| *value);

        let player_id_tag = tags
            .iter()
            .find(|(tag, _)| *tag == GameTag::PlayerId)
            .map(|(_, value)| *value);

        // Update entity
        let entity = self.state.entities_mut().get_or_create(entity_id);
        if let Some(ref cid) = card_id {
            entity.set_card_id(cid);
        }
        for (tag, value) in &tags {
            entity.set_tag(tag.clone(), *value);
        }

        // Link hero entity to player.
        // Only fall back to controller_id when it matches the local player's controller
        // (combat opponent heroes spawn with CONTROLLER=2/14 before PLAYER_ID arrives;
        // falling back to controller_id=2 would overwrite Player #2's hero portrait!).
        if is_bg_hero && let Some(controller_id) = controller {
            let in_play = zone == Some(1);

            let local_player_num = self.state.local_player().map(|p| p.player_number);
            let actual_player_number = player_id_tag
                .filter(|&id| id > 0 && id <= 8)
                .or_else(|| {
                    if local_player_num == Some(controller_id) {
                        Some(controller_id)
                    } else if controller_id > 8 {
                        // Combat dummy controller (e.g. 14) will be remapped when PLAYER_ID arrives
                        Some(controller_id)
                    } else {
                        None
                    }
                });

            if in_play && let Some(actual_player_number) = actual_player_number {
                if let Some(player) = self.state.player_by_number_mut(actual_player_number) {
                    player.hero_entity_id = Some(entity_id);
                    player.hero_card_id = card_id.clone();

                    // Update player name to hero name if current name is a placeholder
                    if player.name.starts_with("Player ")
                        && let Some(hero_name) = card_id
                            .as_ref()
                            .and_then(|cid| hero_name_resolver.and_then(|r| r(cid)))
                    {
                        info!(
                            "Updated player name: {} -> {} (hero_entity={})",
                            player.name, hero_name, entity_id
                        );
                        player.name = hero_name;
                    }

                    info!(
                        "Linked hero {} (id={}) to {} (player_number={})",
                        card_id.as_deref().unwrap_or("unknown"),
                        entity_id,
                        player.name,
                        player.player_number
                    );
                } else {
                    // Create placeholder player
                    debug!(
                        "Hero {} (id={}) has player_id {} but no player exists yet, creating placeholder",
                        card_id.as_deref().unwrap_or("unknown"),
                        entity_id,
                        actual_player_number
                    );

                    let hero_name = card_id
                        .as_ref()
                        .and_then(|cid| hero_name_resolver.and_then(|r| r(cid)))
                        .unwrap_or_else(|| format!("Player {}", actual_player_number));

                    let player = BgPlayer {
                        entity_id: 0,
                        player_number: actual_player_number,
                        hero_entity_id: Some(entity_id),
                        hero_card_id: card_id,
                        name: hero_name,
                        ..Default::default()
                    };
                    self.state.add_player(player);
                }
            }
        }

        vec![]
    }

    fn handle_show_entity(
        &mut self,
        entity_id: EntityId,
        card_id: String,
        tags: Vec<(GameTag, i32)>,
    ) -> Vec<StateChange> {
        let prev_card_id = self
            .state
            .entities()
            .get(entity_id)
            .and_then(|e| e.card_id())
            .map(str::to_string);
        let entity = self.state.entities_mut().get_or_create(entity_id);
        entity.set_card_id(&card_id);
        for (tag, value) in tags {
            entity.set_tag(tag, value);
        }

        // Battlegrounds Hero Reroll token emits `CHANGE_ENTITY` (parsed as Show)
        // updating the same HAND hero entity to a new hero CardID during HeroSelection.
        let is_bg_hero = card_id.contains("_HERO_")
            && !card_id.contains("HERO_PH")
            && !card_id.ends_with('p')
            && !card_id.ends_with("p2");
        if !self.is_catchup
            && self.state.phase() == BgPhase::HeroSelection
            && !card_id.is_empty()
            && prev_card_id.as_deref() != Some(card_id.as_str())
            && is_bg_hero
        {
            info!(
                "=== HERO REROLLED: entity={} {:?} -> {} ===",
                entity_id, prev_card_id, card_id
            );
            return vec![StateChange::HeroRerolled { entity_id, card_id }];
        }
        vec![]
    }

    fn handle_player(
        &mut self,
        entity_id: EntityId,
        player_id: i32,
        name: String,
        account_hi: Option<u64>,
        account_lo: Option<u64>,
    ) -> Vec<StateChange> {
        info!(
            "Player {}: entity_id={}, account_hi={:?}, account_lo={:?}",
            player_id, entity_id, account_hi, account_lo
        );

        let player_name = if name.is_empty() {
            format!("Player {}", player_id)
        } else {
            name
        };

        let mut player = BgPlayer {
            entity_id,
            player_number: player_id,
            name: player_name,
            ..Default::default()
        };

        // Mark as local if has real account IDs
        let has_real_account = matches!(
            (account_hi, account_lo),
            (Some(hi), Some(lo)) if hi > 0 && lo > 0
        );

        let mut changes = vec![];

        if has_real_account {
            player.is_local = true;
            self.state.set_local_player_id(entity_id);
            info!(
                "Local player identified: {} (entity={}, player_id={})",
                player.name, entity_id, player_id
            );

            if let (Some(hi), Some(lo)) = (account_hi, account_lo) {
                self.state.set_account_ids(hi, lo);
                info!("Local player account IDs stored: hi={}, lo={}", hi, lo);

                changes.push(StateChange::LocalPlayerIdentified {
                    entity_id,
                    account_hi: hi,
                    account_lo: lo,
                });
            }
        }

        self.state.add_player(player);
        changes
    }

    fn handle_game_entity(
        &mut self,
        entity_id: EntityId,
        tags: Vec<(GameTag, i32)>,
    ) -> Vec<StateChange> {
        self.state.set_game_entity_id(entity_id);
        let entity = self.state.entities_mut().get_or_create(entity_id);
        for (tag, value) in tags {
            entity.set_tag(tag, value);
        }
        vec![]
    }

    fn handle_hero_choices_available(&mut self, choices: Vec<HeroChoice>) -> Vec<StateChange> {
        info!("=== HERO CHOICES AVAILABLE ({} heroes) ===", choices.len());
        for choice in &choices {
            info!(
                "  - {} (entity={}, card_id={})",
                choice.name, choice.entity_id, choice.card_id
            );
        }
        vec![StateChange::HeroChoicesAvailable { choices }]
    }

    fn handle_hero_selected(&mut self, entity_id: EntityId, card_id: String) -> Vec<StateChange> {
        // Ignore non-hero discoveries (e.g. Master Nguyen picking a Hero Power like
        // TB_BaconShop_HP_086 "Swatting Insects" while phase is still HeroSelection).
        let is_hero_card = card_id.contains("HERO")
            && !card_id.contains("_HP_")
            && !card_id.ends_with('p')
            && !card_id.ends_with('P');
        if !is_hero_card {
            debug!(
                "Ignoring non-hero chosen entity {} (entity={})",
                card_id, entity_id
            );
            return vec![];
        }

        info!("=== HERO SELECTED: {} (entity={}) ===", card_id, entity_id);

        // Only link during HeroSelection phase
        if self.state.phase() == BgPhase::HeroSelection {
            if let Some(player) = self.state.local_player_mut() {
                player.hero_entity_id = Some(entity_id);
                player.hero_card_id = Some(card_id.clone());
                info!(
                    "Linked hero {} (entity={}) to local player {}",
                    card_id, entity_id, player.name
                );
            }

            let entity_id_u32 = u32::try_from(entity_id).unwrap_or(0);
            vec![StateChange::HeroSelected {
                entity_id: entity_id_u32,
                card_id,
            }]
        } else {
            debug!(
                "Ignoring HeroSelected outside HeroSelection phase (phase={:?})",
                self.state.phase()
            );
            vec![]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_controller_new_initializes_empty_state() {
        let controller = GameController::new(false);

        assert!(!controller.is_catchup());
        assert_eq!(controller.state().phase(), BgPhase::None);
        assert_eq!(controller.state().turn(), 0);
        assert_eq!(controller.state().bg_turn(), 0);
        assert!(!controller.state().is_battlegrounds());
    }

    #[test]
    fn test_controller_new_catchup_mode() {
        let controller = GameController::new(true);
        assert!(controller.is_catchup());
    }

    #[test]
    fn test_create_game_emits_game_started() {
        let mut controller = GameController::new(false);

        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Lifecycle(LifecycleEvent::CreateGame { game_entity_id: 1 }),
            None,
        );

        assert_eq!(changes.len(), 1);
        assert!(matches!(changes[0], StateChange::GameStarted));
        assert_eq!(controller.state().game_entity_id(), Some(1));
    }

    #[test]
    fn test_create_game_catchup_no_game_started() {
        let mut controller = GameController::new(true);

        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Lifecycle(LifecycleEvent::CreateGame { game_entity_id: 1 }),
            None,
        );

        assert!(changes.is_empty());
        assert_eq!(controller.state().game_entity_id(), Some(1));
    }

    #[test]
    fn test_phase_transition_to_hero_selection() {
        let mut controller = GameController::new(false);

        // Step=1 (BEGIN_MULLIGAN) triggers hero selection
        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 1,
                tag: GameTag::Step,
                value: 1,
            }),
            None,
        );

        assert_eq!(controller.state().phase(), BgPhase::HeroSelection);
        assert_eq!(controller.state().bg_turn(), 1);
        assert_eq!(changes.len(), 2);
        assert!(matches!(changes[0], StateChange::HeroSelectionStarted));
        assert!(matches!(changes[1], StateChange::TurnAdvanced(1)));
    }

    #[test]
    fn test_phase_transition_hero_selection_to_recruit() {
        let mut controller = GameController::new(false);

        // First go to hero selection
        controller.state_mut().set_phase(BgPhase::HeroSelection);
        controller.state_mut().set_bg_turn(1);

        // BoardVisualState=1 transitions to recruit
        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 1,
                tag: GameTag::BoardVisualState,
                value: 1,
            }),
            None,
        );

        assert_eq!(controller.state().phase(), BgPhase::Recruit);
        assert_eq!(controller.state().bg_turn(), 1); // Still turn 1
        assert_eq!(changes.len(), 1);
        assert!(matches!(changes[0], StateChange::RecruitStarted));
    }

    #[test]
    fn test_phase_transition_recruit_to_combat() {
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::Recruit);
        controller.state_mut().set_bg_turn(1);
        controller.state_mut().set_next_opponent_id(5);

        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 1,
                tag: GameTag::BoardVisualState,
                value: 2,
            }),
            None,
        );

        assert_eq!(controller.state().phase(), BgPhase::Combat);
        assert_eq!(changes.len(), 1);
        assert!(matches!(
            changes[0],
            StateChange::CombatStarted {
                next_opponent_id: Some(5),
                ..
            }
        ));
    }

    #[test]
    fn test_phase_transition_combat_to_recruit_increments_turn() {
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::Combat);
        controller.state_mut().set_bg_turn(1);

        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 1,
                tag: GameTag::BoardVisualState,
                value: 1,
            }),
            None,
        );

        assert_eq!(controller.state().phase(), BgPhase::Recruit);
        assert_eq!(controller.state().bg_turn(), 2);
        assert_eq!(changes.len(), 2);
        assert!(matches!(changes[0], StateChange::TurnAdvanced(2)));
        assert!(matches!(changes[1], StateChange::RecruitStarted));
    }

    /// The odds panel's UI combat window: opens at the live combat start and
    /// stays open across the GameState phase flip (server resolved the fight
    /// while the player is still watching animations), closing only at the
    /// PowerTaskList stream's flip back to the shop.
    #[test]
    fn test_watched_combat_window_outlasts_state_phase_flip() {
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::Recruit);
        controller.state_mut().set_bg_turn(1);
        controller.state_mut().set_next_opponent_id(5);

        // Combat start (GameState stream) opens the window.
        let bvs = |value, ptl| {
            LogEvent::Entity(EntityEvent::BoardVisualStateTag {
                value,
                power_task_list: ptl,
            })
        };
        let changes = controller.process_event::<fn(&str) -> Option<String>>(bvs(2, false), None);
        assert!(matches!(
            changes[0],
            StateChange::CombatStarted {
                next_opponent_id: Some(5),
                is_catchup: false
            }
        ));

        // PowerTaskList duplicate of the same "enter combat" flip: no second
        // CombatStarted, window stays open.
        let changes = controller.process_event::<fn(&str) -> Option<String>>(bvs(2, true), None);
        assert!(changes.is_empty());

        // GameState flip back to shop (server resolved the fight, player is
        // still watching): phase authority flips, window stays open.
        let changes = controller.process_event::<fn(&str) -> Option<String>>(bvs(1, false), None);
        assert_eq!(controller.state().phase(), BgPhase::Recruit);
        assert!(
            !changes
                .iter()
                .any(|c| matches!(c, StateChange::WatchedCombatEnded)),
            "GameState flip must not close the watched combat window"
        );

        // PowerTaskList flip (player stopped watching): window closes.
        let changes = controller.process_event::<fn(&str) -> Option<String>>(bvs(1, true), None);
        assert_eq!(changes.len(), 1);
        assert!(matches!(changes[0], StateChange::WatchedCombatEnded));

        // Late duplicate: no second close.
        let changes = controller.process_event::<fn(&str) -> Option<String>>(bvs(1, true), None);
        assert!(changes.is_empty());
    }

    /// During catch-up each CombatStarted is still emitted (main.rs captures
    /// the opponent board snapshot from it) but tagged `is_catchup: true`.
    #[test]
    fn test_catchup_combat_started_is_tagged() {
        let mut controller = GameController::new(true);
        controller.state_mut().set_phase(BgPhase::Recruit);
        controller.state_mut().set_bg_turn(12);
        controller.state_mut().set_next_opponent_id(7);

        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::BoardVisualStateTag {
                value: 2,
                power_task_list: false,
            }),
            None,
        );

        assert_eq!(controller.state().phase(), BgPhase::Combat);
        assert_eq!(changes.len(), 1);
        assert!(matches!(
            changes[0],
            StateChange::CombatStarted {
                next_opponent_id: Some(7),
                is_catchup: true
            }
        ));

        // Catch-up must not open the UI combat window: the PowerTaskList
        // flip does not emit WatchedCombatEnded while replaying history.
        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::BoardVisualStateTag {
                value: 1,
                power_task_list: true,
            }),
            None,
        );
        assert!(
            !changes
                .iter()
                .any(|c| matches!(c, StateChange::WatchedCombatEnded))
        );
    }

    #[test]
    fn test_game_end_elimination() {
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::Recruit);
        controller.state_mut().set_bg_turn(6);

        // Create local player with hero (starting with 40 health)
        let mut player = BgPlayer {
            entity_id: 2,
            player_number: 1,
            hero_entity_id: Some(100),
            is_local: true,
            name: "LocalPlayer".to_string(),
            ..Default::default()
        };
        player.set_damage(0); // Start with full health
        controller.state_mut().add_player(player);

        // First give them a leaderboard position (so we can report placement)
        controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 100,
                tag: GameTag::PlayerLeaderboardPlace,
                value: 6,
            }),
            None,
        );

        // Eliminate local player by dealing lethal damage (DAMAGE tag >= health)
        // In BG, starting health is typically 40, so damage of 40+ kills them
        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 100, // hero entity
                tag: GameTag::Damage,
                value: 45, // More than starting health
            }),
            None,
        );

        assert_eq!(controller.state().phase(), BgPhase::GameOver);
        assert!(changes.iter().any(|c| matches!(
            c,
            StateChange::GameEnded {
                placement: Some(6),
                ..
            }
        )));
    }

    #[test]
    fn test_game_end_winner() {
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::Combat);
        controller.state_mut().set_bg_turn(10);

        // Create local player with hero (healthy)
        let mut player = BgPlayer {
            entity_id: 2,
            player_number: 1,
            hero_entity_id: Some(100),
            is_local: true,
            name: "LocalPlayer".to_string(),
            ..Default::default()
        };
        player.set_damage(0); // Full health
        controller.state_mut().add_player(player);

        // Add 7 truly eliminated opponents (effective_health <= 0)
        // The winner detection requires 7 other players to be truly eliminated
        for i in 2..=8 {
            let mut opponent = BgPlayer {
                entity_id: i + 100,
                player_number: i,
                hero_entity_id: Some(i + 200),
                is_local: false,
                name: format!("Opponent{}", i),
                leaderboard_place: i, // positions 2-8
                ..Default::default()
            };
            // Set lethal damage to mark as truly eliminated (health <= 0)
            opponent.set_damage(50); // More than starting health
            controller.state_mut().add_player(opponent);
        }

        // Verify we have 7 truly eliminated players (by health)
        assert_eq!(controller.state().truly_eliminated_players_count(), 7);

        // Set leaderboard position to 1 (winner) - should trigger game end now
        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 100,
                tag: GameTag::PlayerLeaderboardPlace,
                value: 1,
            }),
            None,
        );

        assert_eq!(controller.state().phase(), BgPhase::GameOver);
        assert!(changes.iter().any(|c| matches!(
            c,
            StateChange::GameEnded {
                placement: Some(1),
                ..
            }
        )));
    }

    #[test]
    fn test_game_end_not_triggered_early() {
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::Recruit);
        controller.state_mut().set_bg_turn(3); // Too early

        let player = BgPlayer {
            entity_id: 2,
            player_number: 1,
            hero_entity_id: Some(100),
            is_local: true,
            name: "LocalPlayer".to_string(),
            ..Default::default()
        };
        controller.state_mut().add_player(player);

        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 100,
                tag: GameTag::PlayerLeaderboardPlace,
                value: 5,
            }),
            None,
        );

        // Should NOT trigger game end before turn 5
        assert_ne!(controller.state().phase(), BgPhase::GameOver);
        assert!(
            !changes
                .iter()
                .any(|c| matches!(c, StateChange::GameEnded { .. }))
        );
    }

    #[test]
    fn test_first_place_mid_game_does_not_end_game() {
        // This test ensures that being ranked 1st mid-game doesn't falsely trigger game end.
        // The bug was: PlayerLeaderboardPlace=1 would trigger game end, but that just means
        // the player is currently ranked first, NOT that they've won.
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::Combat);
        controller.state_mut().set_bg_turn(6);

        // Create local player (will be set to 1st place)
        let player = BgPlayer {
            entity_id: 2,
            player_number: 1,
            hero_entity_id: Some(100),
            is_local: true,
            name: "LocalPlayer".to_string(),
            leaderboard_place: 0, // Not yet set
            ..Default::default()
        };
        controller.state_mut().add_player(player);

        // Add 3 eliminated opponents (positions 6, 7, 8)
        for (i, place) in [(2, 6), (3, 7), (4, 8)] {
            let opponent = BgPlayer {
                entity_id: i + 100,
                player_number: i,
                hero_entity_id: Some(i + 200),
                is_local: false,
                name: format!("Opponent{}", i),
                leaderboard_place: place, // 6, 7, 8 are all eliminated (>= 5)
                ..Default::default()
            };
            controller.state_mut().add_player(opponent);
        }

        // Add 4 more active opponents (positions 2, 3, 4, 5 - still alive)
        for (i, place) in [(5, 2), (6, 3), (7, 4), (8, 5)] {
            let opponent = BgPlayer {
                entity_id: i + 100,
                player_number: i,
                hero_entity_id: Some(i + 200),
                is_local: false,
                name: format!("Opponent{}", i),
                leaderboard_place: place, // 2, 3, 4 are still playing; 5 is on the edge
                ..Default::default()
            };
            controller.state_mut().add_player(opponent);
        }

        // Only 4 players eliminated (positions 5, 6, 7, 8), need 7 for win
        assert_eq!(controller.state().eliminated_players_count(), 4);

        // Set local player to 1st place - should NOT trigger game end
        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 100,
                tag: GameTag::PlayerLeaderboardPlace,
                value: 1,
            }),
            None,
        );

        // Game should still be in progress
        assert_eq!(controller.state().phase(), BgPhase::Combat);
        assert!(
            !changes
                .iter()
                .any(|c| matches!(c, StateChange::GameEnded { .. }))
        );
    }

    #[test]
    fn test_game_over_recovery() {
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::GameOver);
        controller.state_mut().set_bg_turn(5);

        // BoardVisualState=1 during GameOver should recover
        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 1,
                tag: GameTag::BoardVisualState,
                value: 1,
            }),
            None,
        );

        assert_eq!(controller.state().phase(), BgPhase::Recruit);
        assert!(
            changes
                .iter()
                .any(|c| matches!(c, StateChange::GameStarted))
        );
        assert!(
            changes
                .iter()
                .any(|c| matches!(c, StateChange::RecruitStarted))
        );
    }

    #[test]
    fn test_player_event_creates_player() {
        let mut controller = GameController::new(false);

        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Player(PlayerEvent::Player {
                entity_id: 2,
                player_id: 1,
                name: "TestPlayer".to_string(),
                account_hi: Some(12345),
                account_lo: Some(67890),
            }),
            None,
        );

        assert_eq!(controller.state().players().len(), 1);
        let player = controller.state().local_player().unwrap();
        assert_eq!(player.name, "TestPlayer");
        assert!(player.is_local);

        assert!(changes.iter().any(|c| matches!(
            c,
            StateChange::LocalPlayerIdentified {
                entity_id: 2,
                account_hi: 12345,
                account_lo: 67890
            }
        )));
    }

    #[test]
    fn test_hero_choices_available() {
        let mut controller = GameController::new(false);

        let choices = vec![HeroChoice {
            entity_id: 10,
            card_id: "TB_BaconShop_HERO_01".to_string(),
            name: "A.F.Kay".to_string(),
        }];

        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Player(PlayerEvent::HeroChoicesAvailable {
                choices: choices.clone(),
            }),
            None,
        );

        assert_eq!(changes.len(), 1);
        assert!(
            matches!(&changes[0], StateChange::HeroChoicesAvailable { choices: c } if c.len() == 1)
        );
    }

    #[test]
    fn test_hero_selected_during_hero_selection() {
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::HeroSelection);

        // Create local player
        let player = BgPlayer {
            entity_id: 2,
            player_number: 1,
            is_local: true,
            name: "LocalPlayer".to_string(),
            ..Default::default()
        };
        controller.state_mut().add_player(player);
        controller.state_mut().set_local_player_id(2);

        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Player(PlayerEvent::HeroSelected {
                entity_id: 100,
                card_id: "TB_BaconShop_HERO_01".to_string(),
            }),
            None,
        );

        // Hero should be linked to local player
        let player = controller.state().local_player().unwrap();
        assert_eq!(player.hero_entity_id, Some(100));

        assert_eq!(changes.len(), 1);
        assert!(matches!(
            &changes[0],
            StateChange::HeroSelected { entity_id: 100, card_id } if card_id == "TB_BaconShop_HERO_01"
        ));
    }

    #[test]
    fn test_hero_selected_outside_hero_selection_ignored() {
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::Recruit);

        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Player(PlayerEvent::HeroSelected {
                entity_id: 100,
                card_id: "TB_BaconShop_HERO_01".to_string(),
            }),
            None,
        );

        assert!(changes.is_empty());
    }

    #[test]
    fn test_hero_name_resolver_callback() {
        let mut controller = GameController::new(false);

        // Create entity with card ID first
        let entity = controller.state_mut().entities_mut().get_or_create(100);
        entity.set_card_id("TB_BaconShop_HERO_01");

        // Resolver that maps card ID to name
        let resolver = |card_id: &str| -> Option<String> {
            if card_id == "TB_BaconShop_HERO_01" {
                Some("A.F.Kay".to_string())
            } else {
                None
            }
        };

        // Process leaderboard event which creates opponent
        let _changes = controller.process_event(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 100,
                tag: GameTag::PlayerLeaderboardPlace,
                value: 2,
            }),
            Some(&resolver),
        );

        // Check that the player was created with resolved name
        let player = controller.state().player_by_hero_entity(100);
        assert!(player.is_some());
        assert_eq!(player.unwrap().name, "A.F.Kay");
    }

    /// The game end exactly as Power.log writes it for the local player:
    /// `TAG_CHANGE Entity=HellKaiser#2265 tag=PLAYSTATE value=LOST`, parsed
    /// from text and routed through the BattleTag registry.
    #[test]
    fn test_real_log_playstate_lost_by_battletag_ends_game() {
        use crate::services::log_parser::LogParser;
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::Recruit);
        controller.state_mut().set_bg_turn(11);
        controller.state_mut().add_player(BgPlayer {
            entity_id: 2,
            player_number: 4,
            hero_entity_id: Some(100),
            hero_card_id: Some("TB_BaconShop_HERO_45".to_string()),
            is_local: true,
            name: "Boss Denathrius".to_string(),
            leaderboard_place: 7,
            ..Default::default()
        });
        controller.state_mut().set_local_player_id(2);

        let mut parser = LogParser::new();
        let mut changes = Vec::new();
        for line in [
            "D 18:16:00.0000000 GameState.DebugPrintGame() - PlayerID=4, PlayerName=HellKaiser#2265",
            "D 18:16:02.0000000 GameState.DebugPrintPower() - TAG_CHANGE Entity=HellKaiser#2265 tag=PLAYSTATE value=LOST ",
        ] {
            if let Some(ev) = parser.parse_line(line) {
                changes.extend(controller.process_event::<fn(&str) -> Option<String>>(ev, None));
            }
        }
        assert_eq!(controller.local_battle_tag(), Some("HellKaiser#2265"));
        assert_eq!(controller.state().phase(), BgPhase::GameOver);
        assert!(changes.iter().any(|c| matches!(c, StateChange::GameEnded { placement: Some(7), .. })));
    }

    #[test]
    fn test_playstate_lost_ends_game() {
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::Combat);
        controller.state_mut().set_bg_turn(8);

        // Create local player with entity_id=2 (PLAYSTATE is set on Player entity, not hero)
        let player = BgPlayer {
            entity_id: 2,
            player_number: 1,
            hero_entity_id: Some(100),
            hero_card_id: Some("TB_BaconShop_HERO_01".to_string()),
            is_local: true,
            name: "LocalPlayer".to_string(),
            leaderboard_place: 6,
            ..Default::default()
        };
        controller.state_mut().add_player(player);
        controller.state_mut().set_local_player_id(2);

        // PLAYSTATE=5 (LOST) on entity_id=2 (the Player entity)
        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 2, // Player entity, not hero entity
                tag: GameTag::PlayState,
                value: 5, // LOST
            }),
            None,
        );

        assert_eq!(controller.state().phase(), BgPhase::GameOver);
        assert!(changes.iter().any(|c| matches!(
            c,
            StateChange::GameEnded {
                placement: Some(6),
                hero_card_id: Some(_),
                ..
            }
        )));
    }

    #[test]
    fn test_playstate_won_ends_game() {
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::Combat);
        controller.state_mut().set_bg_turn(15);

        // Create local player
        let player = BgPlayer {
            entity_id: 2,
            player_number: 1,
            hero_entity_id: Some(100),
            hero_card_id: Some("TB_BaconShop_HERO_01".to_string()),
            is_local: true,
            name: "LocalPlayer".to_string(),
            leaderboard_place: 1,
            ..Default::default()
        };
        controller.state_mut().add_player(player);
        controller.state_mut().set_local_player_id(2);

        // PLAYSTATE=4 (WON)
        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 2,
                tag: GameTag::PlayState,
                value: 4, // WON
            }),
            None,
        );

        assert_eq!(controller.state().phase(), BgPhase::GameOver);
        assert!(changes.iter().any(|c| matches!(
            c,
            StateChange::GameEnded {
                placement: Some(1),
                ..
            }
        )));
    }

    #[test]
    fn test_playstate_playing_does_not_end_game() {
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::Combat);
        controller.state_mut().set_bg_turn(5);

        let player = BgPlayer {
            entity_id: 2,
            player_number: 1,
            is_local: true,
            name: "LocalPlayer".to_string(),
            ..Default::default()
        };
        controller.state_mut().add_player(player);
        controller.state_mut().set_local_player_id(2);

        // PLAYSTATE=1 (PLAYING) should not end game
        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 2,
                tag: GameTag::PlayState,
                value: 1, // PLAYING
            }),
            None,
        );

        assert_eq!(controller.state().phase(), BgPhase::Combat);
        assert!(
            !changes
                .iter()
                .any(|c| matches!(c, StateChange::GameEnded { .. }))
        );
    }

    #[test]
    fn test_playstate_opponent_does_not_end_game() {
        let mut controller = GameController::new(false);
        controller.state_mut().set_phase(BgPhase::Combat);
        controller.state_mut().set_bg_turn(8);

        // Local player at entity_id=2
        let local_player = BgPlayer {
            entity_id: 2,
            player_number: 1,
            is_local: true,
            name: "LocalPlayer".to_string(),
            ..Default::default()
        };
        controller.state_mut().add_player(local_player);
        controller.state_mut().set_local_player_id(2);

        // Opponent at entity_id=3
        let opponent = BgPlayer {
            entity_id: 3,
            player_number: 2,
            is_local: false,
            name: "Opponent".to_string(),
            ..Default::default()
        };
        controller.state_mut().add_player(opponent);

        // Opponent's PLAYSTATE=5 (LOST) should NOT end OUR game
        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 3, // Opponent's entity
                tag: GameTag::PlayState,
                value: 5, // LOST
            }),
            None,
        );

        // Game should still be in progress
        assert_eq!(controller.state().phase(), BgPhase::Combat);
        assert!(
            !changes
                .iter()
                .any(|c| matches!(c, StateChange::GameEnded { .. }))
        );
    }

    #[test]
    fn test_playstate_catchup_mode_does_not_emit() {
        let mut controller = GameController::new(true); // Catchup mode
        controller.state_mut().set_phase(BgPhase::Combat);
        controller.state_mut().set_bg_turn(8);

        let player = BgPlayer {
            entity_id: 2,
            player_number: 1,
            is_local: true,
            name: "LocalPlayer".to_string(),
            ..Default::default()
        };
        controller.state_mut().add_player(player);
        controller.state_mut().set_local_player_id(2);

        // Even LOST during catchup should not emit GameEnded
        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 2,
                tag: GameTag::PlayState,
                value: 5, // LOST
            }),
            None,
        );

        // State updated but no event emitted
        assert!(changes.is_empty());
    }

    #[test]
    fn test_player_tech_level_populates_tavern_tier() {
        let mut controller = GameController::new(false);

        // Player entity 2 registers a player
        controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Player(PlayerEvent::Player {
                entity_id: 2,
                player_id: 1,
                name: "TestPlayer".into(),
                account_hi: None,
                account_lo: None,
            }),
            None,
        );

        // PLAYER_TECH_LEVEL on the player entity sets tavern tier
        controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 2,
                tag: GameTag::PlayerTechLevel,
                value: 4,
            }),
            None,
        );

        assert_eq!(controller.state().players()[0].tavern_tier, 4);

        // Tier upgrades update the value
        controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 2,
                tag: GameTag::PlayerTechLevel,
                value: 5,
            }),
            None,
        );

        assert_eq!(controller.state().players()[0].tavern_tier, 5);
    }

    #[test]
    fn test_unknown_tag_change_is_kept_on_entity() {
        let mut controller = GameController::new(false);

        controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 10,
                tag: GameTag::from_name("SOME_FUTURE_TAG"),
                value: 7,
            }),
            None,
        );

        // Distinct unknown names stay distinguishable on the entity
        controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 10,
                tag: GameTag::from_name("ANOTHER_FUTURE_TAG"),
                value: 9,
            }),
            None,
        );

        let entity = controller.state().entities().get(10).expect("entity");
        assert_eq!(
            entity.get_tag(GameTag::from_name("SOME_FUTURE_TAG")),
            Some(7)
        );
        assert_eq!(
            entity.get_tag(GameTag::from_name("ANOTHER_FUTURE_TAG")),
            Some(9)
        );
    }

    // =====================================================================
    // ACC2: mid-combat rerun scheduler (watched window, debounce, cap,
    // combat-entity scope, config switch).
    // =====================================================================

    /// Live combat window with players/heroes/boards resolved — the smallest
    /// state in which a rerun trigger can fire.
    fn combat_window_controller() -> GameController {
        let mut controller = GameController::new(false);
        let state = controller.state_mut();
        state.set_battlegrounds(true);
        state.set_phase(BgPhase::Recruit);
        state.set_bg_turn(3);
        state.set_next_opponent_id(5);
        state.add_player(BgPlayer {
            entity_id: 2,
            player_number: 1,
            is_local: true,
            hero_entity_id: Some(10),
            hero_card_id: Some("TB_BaconShop_HERO_11".into()),
            name: "Local".into(),
            ..Default::default()
        });
        state.add_player(BgPlayer {
            entity_id: 3,
            player_number: 5,
            is_local: false,
            hero_entity_id: Some(20),
            hero_card_id: Some("TB_BaconShop_HERO_22".into()),
            name: "Opponent".into(),
            ..Default::default()
        });
        let entities = state.entities_mut();
        for (id, controller_id) in [(10, 2), (20, 3)] {
            let hero = entities.get_or_create(id);
            hero.set_card_id("HERO_CARD");
            hero.set_tag(GameTag::Zone, 1);
            hero.set_tag(GameTag::Controller, controller_id);
            hero.set_tag(GameTag::CardId, 3); // HERO
        }
        for (id, controller_id, pos) in [(100, 2, 1), (101, 2, 2), (200, 3, 1)] {
            let minion = entities.get_or_create(id);
            minion.set_card_id("BG_MINION");
            minion.set_tag(GameTag::CardId, 4); // MINION
            minion.set_tag(GameTag::Zone, 1);
            minion.set_tag(GameTag::ZonePosition, pos);
            minion.set_tag(GameTag::Controller, controller_id);
            minion.set_tag(GameTag::Atk, 3);
            minion.set_tag(GameTag::Health, 5);
        }
        // Open the watched combat window exactly as the live phase machine
        // does (GameState stream, non-catchup).
        let combat_start = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 1,
                tag: GameTag::BoardVisualState,
                value: 2,
            }),
            None,
        );
        assert!(matches!(
            combat_start[0],
            StateChange::CombatStarted {
                next_opponent_id: Some(5),
                is_catchup: false,
            }
        ));
        controller
    }

    fn damage_event(entity_id: i32) -> LogEvent {
        LogEvent::Entity(EntityEvent::TagChange {
            entity_id,
            tag: GameTag::Damage,
            value: 2,
        })
    }

    fn rerun_count(changes: &[StateChange]) -> usize {
        changes
            .iter()
            .filter(|c| matches!(c, StateChange::OddsRerun { .. }))
            .count()
    }

    /// Shift the debounce clocks into the past so triggers can fire in
    /// tests without real sleeps (fields are same-module private).
    fn age_debounce_clocks(controller: &mut GameController) {
        controller.combat_started_at =
            Some(Instant::now() - MIN_RERUN_INTERVAL - Duration::from_millis(100));
        controller.last_rerun_at = None;
    }

    #[test]
    fn rerun_fires_after_debounce_on_board_damage() {
        let mut controller = combat_window_controller();
        age_debounce_clocks(&mut controller);

        let changes =
            controller.process_event::<fn(&str) -> Option<String>>(damage_event(100), None);
        assert_eq!(rerun_count(&changes), 1, "a debounced trigger must fire");
        assert!(matches!(
            changes.last(),
            Some(StateChange::OddsRerun { opponent_id: 5, .. })
        ));
    }

    #[test]
    fn rerun_debounces_rapid_tag_stream() {
        let mut controller = combat_window_controller();
        age_debounce_clocks(&mut controller);

        // First change fires; a second one 0 ms later must be swallowed.
        controller.process_event::<fn(&str) -> Option<String>>(damage_event(100), None);
        let second =
            controller.process_event::<fn(&str) -> Option<String>>(damage_event(200), None);
        assert_eq!(
            rerun_count(&second),
            0,
            "no rerun within the debounce interval"
        );

        // After the debounce elapses the NEXT meaningful change fires.
        controller.last_rerun_at =
            Some(Instant::now() - MIN_RERUN_INTERVAL - Duration::from_millis(1));
        let third = controller.process_event::<fn(&str) -> Option<String>>(damage_event(200), None);
        assert_eq!(rerun_count(&third), 1);
    }

    #[test]
    fn rerun_cap_is_four_per_combat() {
        let mut controller = combat_window_controller();
        let mut fired = 0;
        for _ in 0..8 {
            age_debounce_clocks(&mut controller);
            let changes =
                controller.process_event::<fn(&str) -> Option<String>>(damage_event(100), None);
            fired += rerun_count(&changes);
        }
        assert_eq!(fired, 4, "hard cap: no more than 4 reruns per combat");
    }

    #[test]
    fn rerun_disabled_via_config_switch() {
        let mut controller = combat_window_controller();
        controller.set_mid_combat_reruns(false);
        age_debounce_clocks(&mut controller);

        let changes =
            controller.process_event::<fn(&str) -> Option<String>>(damage_event(100), None);
        assert_eq!(
            rerun_count(&changes),
            0,
            "config OFF suppresses all rerun triggers"
        );
    }

    #[test]
    fn reruns_stop_when_the_watched_window_closes() {
        let mut controller = combat_window_controller();
        age_debounce_clocks(&mut controller);
        controller.process_event::<fn(&str) -> Option<String>>(damage_event(100), None);

        // Player stops watching (PowerTaskList flip): window closes.
        controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::BoardVisualStateTag {
                value: 1,
                power_task_list: true,
            }),
            None,
        );

        let changes =
            controller.process_event::<fn(&str) -> Option<String>>(damage_event(200), None);
        assert_eq!(rerun_count(&changes), 0, "no reruns after the window");
    }

    #[test]
    fn reruns_continue_through_the_state_phase_flip_into_recruit() {
        let mut controller = combat_window_controller();
        age_debounce_clocks(&mut controller);

        // GameState stream flips back to the shop ~1.3 s into combat —
        // the player is STILL watching, so reruns must keep firing.
        controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 1,
                tag: GameTag::BoardVisualState,
                value: 1,
            }),
            None,
        );
        let changes =
            controller.process_event::<fn(&str) -> Option<String>>(damage_event(200), None);
        assert_eq!(
            rerun_count(&changes),
            1,
            "watched window governs, not the GameState phase"
        );
    }

    #[test]
    fn hero_and_player_entities_never_trigger_reruns() {
        let mut controller = combat_window_controller();
        age_debounce_clocks(&mut controller);

        // Hero damage (entity 10 = local hero) must not re-model the fight.
        let changes =
            controller.process_event::<fn(&str) -> Option<String>>(damage_event(10), None);
        assert_eq!(rerun_count(&changes), 0);
        // Player entity damage likewise.
        let changes = controller.process_event::<fn(&str) -> Option<String>>(damage_event(2), None);
        assert_eq!(
            rerun_count(&changes),
            0,
            "player entity is not a combat entity"
        );
    }

    #[test]
    fn non_stat_tags_do_not_trigger() {
        let mut controller = combat_window_controller();
        age_debounce_clocks(&mut controller);

        let changes = controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChange {
                entity_id: 100,
                tag: GameTag::Taunt,
                value: 0,
            }),
            None,
        );
        assert_eq!(rerun_count(&changes), 0, "TAUNT is not a rerun trigger tag");
    }

    #[test]
    fn rerun_debounce_starts_at_combat_start_not_before_it() {
        let mut controller = combat_window_controller();
        // combat_started_at is fresh (right now): the tag flood right at
        // combat start must NOT fire an immediate rerun.
        let changes =
            controller.process_event::<fn(&str) -> Option<String>>(damage_event(100), None);
        assert_eq!(rerun_count(&changes), 0, "debounce starts at combat start");
    }

    /// Power.log addresses player entities in TAG_CHANGE lines by battle tag
    /// (`Entity=moandip#2455`); those carry the globalInfo counters. The
    /// controller must resolve them via the DebugPrintGame battle-tag
    /// registry onto the player entity's tag map.
    #[test]
    fn test_battle_tag_named_tag_change_resolves_to_player_entity() {
        let mut controller = GameController::new(false);

        // Player 5 registered with entity id 17, then announced as
        // moandip#2455.
        controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Player(PlayerEvent::Player {
                entity_id: 17,
                player_id: 5,
                name: "TestPlayer".into(),
                account_hi: None,
                account_lo: None,
            }),
            None,
        );
        controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Player(PlayerEvent::BattleTag {
                player_id: 5,
                name: "moandip#2455".into(),
            }),
            None,
        );
        controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChangeNamed {
                name: "moandip#2455".into(),
                tag: GameTag::from_name("4212"), // BACON_GOLD_SPENT_THIS_GAME
                value: 12,
            }),
            None,
        );

        let entity = controller
            .state()
            .entities()
            .get(17)
            .expect("player entity");
        assert_eq!(
            entity.get_tag(GameTag::Unknown("4212".into())),
            Some(12),
            "named TAG_CHANGE must land on the player entity"
        );

        // Unregistered battle tag must be dropped, not crash or guess.
        controller.process_event::<fn(&str) -> Option<String>>(
            LogEvent::Entity(EntityEvent::TagChangeNamed {
                name: "stranger#1".into(),
                tag: GameTag::Unknown("4212".into()),
                value: 5,
            }),
            None,
        );
    }
}
