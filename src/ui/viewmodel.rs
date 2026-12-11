//! ViewModel infrastructure for cross-thread UI updates.
//!
//! Provides a message-based system for updating the UI from the
//! background log processing thread.
//!
//! Messages are organized into domain-specific enums for better organization:
//! - `GameCommand` - game lifecycle and phase events
//! - `HeroPickingCommand` - hero selection phase events
//! - `WindowCommand` - Hearthstone process and window events
//! - `OpponentCommand` - opponent tracking and screenshot events

use async_channel::{Receiver, Sender};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::services::bg_hero_stats::HeroMultiMmrStats;
use crate::services::log_parser::HeroChoice;
use crate::services::x11_geometry::WindowGeometry;
use crate::ui::hero_picking_viewmodel::HeroStatsDisplay;

/// Game lifecycle and phase events.
#[derive(Debug, Clone)]
pub enum GameCommand {
    /// Turn number has changed.
    TurnChanged(u32),
    /// A new game has started.
    Started {
        /// Unique identifier for this game, derived from log timestamp.
        /// Used for screenshot storage persistence across tracker restarts.
        game_id: String,
    },
    /// The current game has ended.
    Ended,
    /// Hero selection phase started.
    HeroSelectionStarted,
    /// Combat phase started.
    CombatStarted,
    /// Recruit phase started.
    RecruitStarted,
    /// The player stopped watching the combat (PowerTaskList animation
    /// queue finished) — the odds panel's flip-back point.
    WatchedCombatEnded,
    /// Mid-game catchup has completed.
    /// Sent after all historical events have been processed and before tail mode begins.
    CatchupComplete {
        /// Current turn number after catchup (0 if no game active).
        turn: u32,
        /// Whether a game is currently active after catchup.
        is_game_active: bool,
        /// Game ID for screenshot storage persistence (if game is active).
        /// Derived from CREATE_GAME log timestamp during catchup.
        game_id: Option<String>,
    },
}

/// Hero selection phase events.
#[derive(Debug, Clone)]
pub enum HeroPickingCommand {
    /// Hero choices are available (hero selection phase).
    ChoicesAvailable {
        /// Available hero choices
        choices: Vec<HeroChoice>,
    },
    /// Hero stats loaded from API.
    StatsLoaded {
        /// Stats by DBF ID
        stats: Vec<(i32, HeroStatsDisplay)>,
    },
    /// Multi-MMR hero tier & winrate stats loaded (keyed by hero card ID).
    MultiStatsLoaded {
        /// Stats by card ID
        stats: Vec<(String, HeroMultiMmrStats)>,
    },
    /// Hero guides loaded from API.
    GuidesLoaded {
        /// Guides by DBF ID
        guides: Vec<(i32, String)>,
    },
    /// DBF IDs resolved for hero choices.
    /// Sent before stats/guides to allow matching by DBF ID.
    DbfIdsResolved {
        /// Card ID to DBF ID mapping
        card_id_to_dbf_id: Vec<(String, i32)>,
    },
    /// Hero stats loading failed.
    StatsError {
        /// Error message
        message: String,
    },
    /// A hero slot was rerolled via a Battlegrounds reroll token.
    HeroRerolled {
        /// Entity ID of the rerolled hero slot
        entity_id: i32,
        /// New hero card ID
        card_id: String,
        /// Resolved display name for the new hero
        name: String,
        /// Multi-MMR stats for the new hero (if found)
        stats: Option<HeroMultiMmrStats>,
    },
    /// A hero was selected (hero selection complete).
    Selected {
        /// Entity ID of selected hero
        entity_id: u32,
        /// Card ID of selected hero
        card_id: String,
    },
}

/// Hearthstone process and window events.
#[derive(Debug, Clone)]
pub enum WindowCommand {
    /// Hearthstone process started running.
    HearthstoneRunning,
    /// Hearthstone process stopped.
    HearthstoneStopped,
    /// Hearthstone window geometry changed.
    GeometryChanged(WindowGeometry),
    /// Hearthstone window geometry lost (window closed but process may still run).
    GeometryLost,
}

/// Opponent tracking and screenshot events.
#[derive(Debug, Clone)]
pub enum OpponentCommand {
    /// Opponent list updated (for hover detection).
    /// Sent when leaderboard order changes or players are eliminated.
    ListUpdated {
        /// Player numbers in leaderboard order (1-8), excluding local player.
        player_numbers: Vec<i32>,
        /// Player names keyed by player number.
        player_names: std::collections::HashMap<i32, String>,
    },
    /// Cursor entered an opponent portrait in the leaderboard.
    HoverEnter {
        /// The opponent player's ID.
        player_id: i32,
        /// Cursor X position (screen coordinates).
        cursor_x: i32,
        /// Cursor Y position (screen coordinates).
        cursor_y: i32,
    },
    /// Cursor left all opponent portraits.
    HoverLeave,
}

/// Composition guides panel events.
#[derive(Debug, Clone)]
pub enum CompositionCommand {
    /// Composition guides loaded from API.
    GuidesLoaded {
        /// Raw API response data
        guides: Vec<crate::services::api::hsreplay::CompositionGuide>,
    },
    /// Failed to load composition guides.
    LoadError {
        /// Error message
        message: String,
    },
    /// Toggle panel visibility.
    ToggleVisibility,
    /// Toggle expansion of a specific composition.
    ToggleExpanded {
        /// Composition ID to toggle
        id: i32,
    },
}

/// Combat odds panel events.
#[derive(Debug, Clone)]
pub enum OddsCommand {
    /// The simulation for the current combat succeeded.
    Computed {
        /// Opponent display name ("Odds vs <opponent>").
        opponent_name: String,
        /// Win rate in percent.
        win_pct: f64,
        /// Tie rate in percent.
        tie_pct: f64,
        /// Loss rate in percent.
        loss_pct: f64,
        /// Number of sims the sidecar actually ran.
        sims: u32,
    },
    /// A transient simulation failure (sidecar crash, timeout, mapper error).
    /// The odds panel hides silently for this combat.
    TransientFailed {
        /// Opponent display name (for log context only).
        opponent_name: String,
    },
    /// A setup failure (Node.js missing / sidecar unusable). The odds panel
    /// shows a short visible message instead of odds.
    SetupFailed {
        /// Short user-facing message (e.g. "Install Node.js for combat odds").
        message: String,
    },
}

/// Constructed (Standard / Wild / Twist / Arena) overlay events.
#[derive(Debug, Clone)]
pub enum ConstructedCommand {
    /// Updated Constructed match snapshot ready to render.
    Snapshot(Box<crate::constructed::ConstructedSnapshot>),
    /// Hide Constructed overlay (match ended or switched to BG/menu).
    Clear,
}

/// Top-level UI command enum containing all domain-specific message types.
///
/// Messages sent from the log processing thread to update the UI.
#[derive(Debug, Clone)]
pub enum UiCommand {
    /// Game lifecycle and phase events.
    Game(GameCommand),
    /// Hero selection phase events.
    HeroPicking(HeroPickingCommand),
    /// Window and process events.
    Window(WindowCommand),
    /// Opponent tracking events.
    Opponent(OpponentCommand),
    /// Composition guides events.
    Composition(CompositionCommand),
    /// Combat odds events.
    Odds(OddsCommand),
    /// Constructed deck tracker events.
    Constructed(ConstructedCommand),
}

/// Type alias for backward compatibility during migration.
pub type UiMessage = UiCommand;

/// Shared game state for UI display.
///
/// Uses atomic operations for thread-safe access without locks.
#[derive(Debug)]
pub struct GameViewModel {
    /// Current turn number (0 if no game active).
    turn: AtomicU32,
    /// Whether a game is currently active.
    is_game_active: AtomicBool,
}

impl GameViewModel {
    /// Create a new game view model.
    pub fn new() -> Self {
        Self {
            turn: AtomicU32::new(0),
            is_game_active: AtomicBool::new(false),
        }
    }

    /// Get the current turn number.
    pub fn turn(&self) -> u32 {
        self.turn.load(Ordering::Relaxed)
    }

    /// Set the current turn number.
    pub fn set_turn(&self, turn: u32) {
        self.turn.store(turn, Ordering::Relaxed);
    }

    /// Check if a game is currently active.
    pub fn is_game_active(&self) -> bool {
        self.is_game_active.load(Ordering::Relaxed)
    }

    /// Set the game active state.
    pub fn set_game_active(&self, active: bool) {
        self.is_game_active.store(active, Ordering::Relaxed);
    }

    /// Process a UI message and update state accordingly.
    pub fn handle_message(&self, message: &UiCommand) {
        match message {
            UiCommand::Game(game_cmd) => match game_cmd {
                GameCommand::TurnChanged(turn) => {
                    self.set_turn(*turn);
                }
                GameCommand::Started { .. } => {
                    self.set_game_active(true);
                    self.set_turn(0);
                }
                GameCommand::Ended => {
                    self.set_game_active(false);
                }
                GameCommand::HeroSelectionStarted
                | GameCommand::CombatStarted
                | GameCommand::RecruitStarted
                | GameCommand::WatchedCombatEnded => {
                    // Phase changes don't affect current state fields
                    // These are handled by their respective UI components
                }
                GameCommand::CatchupComplete {
                    turn,
                    is_game_active,
                    game_id: _,
                } => {
                    self.set_turn(*turn);
                    self.set_game_active(*is_game_active);
                }
            },
            UiCommand::Window(_) => {
                // Window visibility and geometry are handled directly in main.rs
                // These don't affect the game viewmodel state
            }
            UiCommand::HeroPicking(_) => {
                // Hero picking events are handled by HeroPickingViewModel
                // These don't affect the basic game viewmodel state
            }
            UiCommand::Opponent(_) => {
                // Opponent list updates and hover events are handled by hover detection code
                // These don't affect the basic game viewmodel state
            }
            UiCommand::Composition(_) => {
                // Composition events are handled by CompositionGuidesViewModel
                // These don't affect the basic game viewmodel state
            }
            UiCommand::Odds(_) => {
                // Odds events are handled by OddsViewModel via UiMessageHandler
                // These don't affect the basic game viewmodel state
            }
            UiCommand::Constructed(_) => {
                // Constructed overlay state is routed by UiMessageHandler
            }
        }
    }
}

impl Default for GameViewModel {
    fn default() -> Self {
        Self::new()
    }
}

/// Create an async channel for sending UI messages from background threads.
///
/// Uses a bounded channel with capacity of 1000 messages to provide backpressure
/// during rapid log parsing (e.g., catchup mode). If the channel fills up,
/// senders will block until the GTK main loop processes messages.
///
/// Returns a tuple of (Sender, Receiver) where:
/// - Sender can be cloned and sent to background threads
/// - Receiver should be consumed in the glib main context using spawn_future_local
pub fn create_ui_channel() -> (Sender<UiMessage>, Receiver<UiMessage>) {
    async_channel::bounded(1000)
}

/// Handle for sending UI messages from background threads.
#[derive(Clone)]
pub struct UiSender {
    sender: Sender<UiCommand>,
}

impl UiSender {
    /// Create a new UI sender from an async-channel Sender.
    pub fn new(sender: Sender<UiCommand>) -> Self {
        Self { sender }
    }

    /// Send a UI message.
    ///
    /// Returns an error if the receiver has been dropped.
    pub fn send(&self, message: UiCommand) -> Result<(), async_channel::SendError<UiCommand>> {
        self.sender.send_blocking(message)
    }

    /// Send a turn changed message.
    pub fn send_turn_changed(&self, turn: u32) -> Result<(), async_channel::SendError<UiCommand>> {
        self.send(UiCommand::Game(GameCommand::TurnChanged(turn)))
    }

    /// Send a game started message.
    pub fn send_game_started(
        &self,
        game_id: String,
    ) -> Result<(), async_channel::SendError<UiCommand>> {
        self.send(UiCommand::Game(GameCommand::Started { game_id }))
    }

    /// Send a game ended message.
    pub fn send_game_ended(&self) -> Result<(), async_channel::SendError<UiCommand>> {
        self.send(UiCommand::Game(GameCommand::Ended))
    }

    /// Send a catchup complete message.
    pub fn send_catchup_complete(
        &self,
        turn: u32,
        is_game_active: bool,
        game_id: Option<String>,
    ) -> Result<(), async_channel::SendError<UiCommand>> {
        self.send(UiCommand::Game(GameCommand::CatchupComplete {
            turn,
            is_game_active,
            game_id,
        }))
    }
}
