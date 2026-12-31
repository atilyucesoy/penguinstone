//! UI Message Handler for routing UiCommand messages to appropriate components.
//!
//! This module extracts the message handling logic from main.rs into a testable,
//! single-responsibility struct. The `UiMessageHandler` receives UiCommand messages
//! from the background thread and dispatches them to the appropriate UI components.
//!
//! Architecture:
//! ```text
//! Tokio Runtime (background)
//!         │
//!         │ async_channel
//!         ▼
//! UiMessageHandler (GTK main thread)
//!         │
//!    ┌────┴────┬────────┬──────────┬──────────┐
//!    ▼         ▼        ▼          ▼          ▼
//! Overlay  HeroWindow  Control  Opponent  Composition
//!                       Bar      List      Window
//! ```

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, RwLock};

use tracing::{debug, info, warn};

use crate::services::opponent_board::OpponentBoards;
use crate::services::x11_geometry::WindowGeometry;
use crate::ui::panels::CompositionGuidesWindow;
use crate::ui::panels::control_bar::ControlBarWindow;
use crate::ui::panels::hero_picking_window::HeroPickingWindow;
use crate::ui::panels::odds_panel::OddsPanelWindow;
use crate::ui::panels::opponent_board_popup::OpponentBoardPopup;
use crate::ui::panels::opponent_list::{OpponentInfo, OpponentListWindow};
use crate::ui::{
    CompositionCommand, CompositionGuidesViewModel, ConstructedCommand, ConstructedOverlaySuite,
    GameCommand, GameViewModel, HeroPickingCommand, HeroPickingViewModel, OddsCommand,
    OddsViewModel, OpponentCommand, OverlayManager, UiCommand, WindowCommand,
};

/// Handles all UiCommand message routing to UI components.
///
/// This struct encapsulates all the state and logic previously spread across
/// the large async closure in main.rs. It provides:
///
/// - Clean separation of concerns (one handler method per command category)
/// - Testable design (state and dependencies are explicit)
/// - Reduced cognitive load (main.rs orchestrates, handler handles)
///
/// # State Management
///
/// The handler tracks two visibility states:
/// - `hs_running`: Whether Hearthstone process is running
/// - `bg_active`: Whether a Battlegrounds game is active
///
/// The overlay is shown only when BOTH conditions are true.
pub struct UiMessageHandler {
    // UI Components
    overlay: Rc<OverlayManager>,
    hero_window: Rc<HeroPickingWindow>,
    composition_window: Rc<CompositionGuidesWindow>,
    control_bar: Rc<ControlBarWindow>,
    opponent_list: Rc<OpponentListWindow>,
    opponent_popup: Rc<OpponentBoardPopup>,
    odds_window: Rc<OddsPanelWindow>,

    // ViewModels
    game_viewmodel: Arc<GameViewModel>,
    hero_viewmodel: Arc<RwLock<HeroPickingViewModel>>,
    composition_viewmodel: Arc<RwLock<CompositionGuidesViewModel>>,
    odds_viewmodel: Arc<RwLock<OddsViewModel>>,

    // Current game window geometry (for any popups that need it)
    current_geometry: Rc<RefCell<Option<WindowGeometry>>>,

    // Log-derived opponent board memory (shared with the log loop); the
    // popup reads snapshots from here on hover.
    opponent_boards: Arc<OpponentBoards>,

    // Visibility state
    hs_running: Cell<bool>,
    bg_active: Cell<bool>,
    /// Log replay at startup finished (live events from here on).
    caught_up: Cell<bool>,
    /// Optional Constructed (Standard/Wild/Arena) overlay suite.
    constructed_overlay: RefCell<Option<Rc<ConstructedOverlaySuite>>>,
}

impl UiMessageHandler {
    /// Create a new message handler with all required dependencies.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        overlay: Rc<OverlayManager>,
        hero_window: Rc<HeroPickingWindow>,
        composition_window: Rc<CompositionGuidesWindow>,
        control_bar: Rc<ControlBarWindow>,
        opponent_list: Rc<OpponentListWindow>,
        opponent_popup: Rc<OpponentBoardPopup>,
        odds_window: Rc<OddsPanelWindow>,
        game_viewmodel: Arc<GameViewModel>,
        hero_viewmodel: Arc<RwLock<HeroPickingViewModel>>,
        composition_viewmodel: Arc<RwLock<CompositionGuidesViewModel>>,
        odds_viewmodel: Arc<RwLock<OddsViewModel>>,
        opponent_boards: Arc<OpponentBoards>,
        current_geometry: Rc<RefCell<Option<WindowGeometry>>>,
        hs_running_initial: bool,
    ) -> Self {
        Self {
            overlay,
            hero_window,
            composition_window,
            control_bar,
            opponent_list,
            opponent_popup,
            odds_window,
            game_viewmodel,
            hero_viewmodel,
            composition_viewmodel,
            odds_viewmodel,
            opponent_boards,
            current_geometry,
            hs_running: Cell::new(hs_running_initial),
            bg_active: Cell::new(false),
            caught_up: Cell::new(false),
            constructed_overlay: RefCell::new(None),
        }
    }

    /// Attach the Constructed (Standard/Wild/Arena) overlay suite.
    pub fn set_constructed_overlay(&self, suite: Rc<ConstructedOverlaySuite>) {
        *self.constructed_overlay.borrow_mut() = Some(suite);
    }

    /// Handle a UI command by dispatching to the appropriate handler method.
    ///
    /// This is the main entry point called from the glib message loop.
    pub fn handle(&self, message: UiCommand) {
        debug!("UiMessageHandler received: {:?}", message);

        match &message {
            UiCommand::Window(cmd) => self.handle_window(cmd),
            UiCommand::HeroPicking(cmd) => self.handle_hero_picking(cmd),
            UiCommand::Game(cmd) => self.handle_game(cmd),
            UiCommand::Opponent(cmd) => self.handle_opponent(cmd),
            UiCommand::Composition(cmd) => self.handle_composition(cmd),
            UiCommand::Odds(cmd) => self.handle_odds(cmd),
            UiCommand::Constructed(cmd) => self.handle_constructed(cmd),
        }

        // Update the game viewmodel with the message
        self.game_viewmodel.handle_message(&message);
    }

    fn hide_bg_panels(&self) {
        self.bg_active.set(false);
        self.overlay.hide();
        self.control_bar.hide();
        self.update_odds_gate();
        self.odds_window.hide();
        self.opponent_popup.hide();
        self.opponent_list.hide();
        self.hero_window.hide();
        self.composition_window.hide();
    }

    fn handle_constructed(&self, cmd: &ConstructedCommand) {
        let suite = self.constructed_overlay.borrow().clone();
        let Some(suite) = suite else {
            return;
        };
        match cmd {
            ConstructedCommand::Snapshot(snap) => {
                if snap.active {
                    self.hide_bg_panels();
                    suite.apply_snapshot((**snap).clone());
                } else {
                    suite.hide();
                }
            }
            ConstructedCommand::Clear => {
                suite.hide();
            }
        }
    }

    /// Handle window-related commands (Hearthstone process and geometry).
    fn handle_window(&self, cmd: &WindowCommand) {
        match cmd {
            WindowCommand::HearthstoneRunning => {
                self.hs_running.set(true);
                GAME_RUNNING.store(true, std::sync::atomic::Ordering::SeqCst);
                GAME_SEEN.store(true, std::sync::atomic::Ordering::SeqCst);
                info!("Hearthstone detected");
                // Keep the odds viewmodel's overlay gate in sync (Bug 3: it
                // was only updated on HearthstoneStopped, so the gate stayed
                // closed forever on mid-game restarts and the panel's
                // visibility poll hid it behind its own gate).
                self.update_odds_gate();

                // Only show overlay if BG game is already active (mid-game tracker start)
                if self.bg_active.get() {
                    info!("BG game active - showing overlay");
                    self.show_game_panels();
                } else {
                    info!("Waiting for BG game to start");
                }
            }
            WindowCommand::HearthstoneStopped => {
                info!("Hearthstone stopped - hiding overlay");
                self.hs_running.set(false);
                GAME_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
                schedule_quit_if_game_stays_closed();
                self.bg_active.set(false);
                self.overlay.hide();
                self.control_bar.hide();
                self.update_odds_gate();
                self.odds_window.hide();

                // Hide all UI elements
                self.opponent_popup.hide();
                self.opponent_list.hide();
                self.opponent_list.clear();
                self.hero_window.hide();
                self.composition_window.hide();
                self.odds_window.hide();
                if let Some(ref suite) = *self.constructed_overlay.borrow() {
                    suite.hide();
                }
                if let Ok(mut vm) = self.odds_viewmodel.write() {
                    vm.on_game_ended();
                }
            }
            WindowCommand::GeometryChanged(raw_geometry) => {
                debug!(
                    "Hearthstone window geometry: x={}, y={}, {}x{}",
                    raw_geometry.x, raw_geometry.y, raw_geometry.width, raw_geometry.height
                );
                // Legacy logical-coordinate panels (overlay, opponent_list, composition,
                // control_bar, opponent_popup) expect GTK logical units (divided by ui_scale).
                // Modern `game_anchor::place` panels (hero_window, odds_window,
                // constructed_overlay) divide by monitor.scale_factor() themselves and MUST
                // receive raw physical X11 geometry to avoid double-scaling on 4K/HiDPI.
                let scale = crate::ui::layer::ui_scale();
                let logical_geometry = if scale > 1 {
                    WindowGeometry {
                        x: raw_geometry.x / scale,
                        y: raw_geometry.y / scale,
                        width: raw_geometry.width / scale as u32,
                        height: raw_geometry.height / scale as u32,
                    }
                } else {
                    *raw_geometry
                };

                // Always update geometry (even when hidden) so it's ready when we show
                self.overlay.update_geometry(Some(logical_geometry));

                // Track final game window geometry for panel/popup positioning
                *self.current_geometry.borrow_mut() = Some(logical_geometry);

                // Update logical-coordinate panels
                self.opponent_list.update_geometry(
                    logical_geometry.x,
                    logical_geometry.y,
                    logical_geometry.width,
                    logical_geometry.height,
                );
                self.composition_window.update_geometry(
                    logical_geometry.x,
                    logical_geometry.y,
                    logical_geometry.width,
                    logical_geometry.height,
                );
                self.control_bar.update_geometry(
                    logical_geometry.x,
                    logical_geometry.y,
                    logical_geometry.width,
                    logical_geometry.height,
                );
                self.opponent_popup.set_game_geometry(
                    logical_geometry.x,
                    logical_geometry.y,
                    logical_geometry.width,
                    logical_geometry.height,
                );

                // Update `game_anchor::place` panels with raw physical X11 geometry
                self.hero_window.update_geometry(
                    raw_geometry.x,
                    raw_geometry.y,
                    raw_geometry.width,
                    raw_geometry.height,
                );
                self.odds_window.update_geometry(
                    raw_geometry.x,
                    raw_geometry.y,
                    raw_geometry.width,
                    raw_geometry.height,
                );
                if let Some(ref suite) = *self.constructed_overlay.borrow() {
                    suite.update_geometry(Some(*raw_geometry));
                }
            }
            WindowCommand::GeometryLost => {
                debug!("Hearthstone window geometry lost");
                self.overlay.update_geometry(None);
                *self.current_geometry.borrow_mut() = None;
                if let Some(ref suite) = *self.constructed_overlay.borrow() {
                    suite.update_geometry(None);
                }
            }
        }
    }

    /// Handle hero picking commands.
    fn handle_hero_picking(&self, cmd: &HeroPickingCommand) {
        match cmd {
            HeroPickingCommand::ChoicesAvailable { choices } => {
                info!("UI: Hero choices available ({} heroes)", choices.len());
                if let Ok(mut vm) = self.hero_viewmodel.write() {
                    vm.set_bracket(crate::ui::user_layout::bg_hero_mmr_bracket());
                    vm.set_choices(choices.clone());
                }
                if self.hs_running.get() && crate::ui::user_layout::bg_hero_picker_auto() {
                    self.hero_window.show();
                }
            }
            HeroPickingCommand::StatsLoaded { stats } => {
                info!("UI: Hero stats loaded ({} entries)", stats.len());
                if let Ok(mut vm) = self.hero_viewmodel.write() {
                    vm.set_stats(stats.clone());
                    vm.sort_by_placement();
                }
            }
            HeroPickingCommand::MultiStatsLoaded { stats } => {
                info!("UI: Multi-MMR hero stats loaded ({} entries)", stats.len());
                if let Ok(mut vm) = self.hero_viewmodel.write() {
                    // Keep exact Entities[0..n] left-to-right screen order so each
                    // floating stat card lands physically above its hero portrait.
                    vm.set_bracket(crate::ui::user_layout::bg_hero_mmr_bracket());
                    vm.set_multi_stats(stats.clone());
                }
            }
            HeroPickingCommand::GuidesLoaded { guides } => {
                info!("UI: Hero guides loaded ({} entries)", guides.len());
                if let Ok(mut vm) = self.hero_viewmodel.write() {
                    vm.set_guides(guides.clone());
                }
            }
            HeroPickingCommand::DbfIdsResolved { card_id_to_dbf_id } => {
                info!(
                    "UI: Hero DBF IDs resolved ({} entries)",
                    card_id_to_dbf_id.len()
                );
                if let Ok(mut vm) = self.hero_viewmodel.write() {
                    for (card_id, dbf_id) in card_id_to_dbf_id {
                        vm.set_dbf_id_for_card(card_id, *dbf_id);
                    }
                }
            }
            HeroPickingCommand::StatsError { message } => {
                warn!("UI: Hero stats error: {}", message);
                if let Ok(mut vm) = self.hero_viewmodel.write() {
                    vm.set_error(message.clone());
                }
            }
            HeroPickingCommand::HeroRerolled {
                entity_id,
                card_id,
                name,
                stats,
            } => {
                info!(
                    "UI: Hero slot rerolled (entity={}) -> {} ({})",
                    entity_id, name, card_id
                );
                if let Ok(mut vm) = self.hero_viewmodel.write() {
                    vm.on_hero_rerolled(*entity_id, card_id.clone(), name.clone(), stats.clone());
                }
            }
            HeroPickingCommand::Selected { entity_id, card_id } => {
                info!("UI: Hero selected - {} (entity={})", card_id, entity_id);
                if let Ok(mut vm) = self.hero_viewmodel.write() {
                    if vm.is_loading() {
                        info!("UI: Hero selected while loading, marking for delayed selection");
                        vm.on_hero_selected_pending(card_id);
                    } else if vm.on_hero_selected(card_id) {
                        info!("UI: Hero guide updated to show selected hero");
                    } else {
                        warn!("UI: Selected hero {} not found in choices", card_id);
                        vm.clear();
                    }
                }
                // Auto-hide the Hero Picker once the player picks their hero, unless
                // they explicitly pinned the Hero Guide open in the Hub.
                if !crate::ui::user_layout::bg_hero_guide_visible() {
                    self.hero_window.hide();
                }
            }
        }
    }

    /// Shows the in-game panels (overlay, control bar, odds).
    fn show_game_panels(&self) {
        self.overlay.show();
        self.control_bar.show();
        self.odds_window.show();
    }

    /// The Battlegrounds menu is on screen, so no game is running. If we
    /// still think one is (its end wasn't in the log, e.g. the tracker was
    /// restarted mid-game), close it out like a normal game end.
    pub fn on_menu_seen(&self) {
        crate::services::session::clear_counters();
        if self.bg_active.get() {
            info!("Battlegrounds menu on screen while a game was active - treating it as ended");
            crate::services::session::record_missed_game_end();
            self.handle_game(&GameCommand::Ended);
        }
    }

    /// Handle game lifecycle commands.
    fn handle_game(&self, cmd: &GameCommand) {
        match cmd {
            GameCommand::Started { game_id } => {
                if let Some(ref suite) = *self.constructed_overlay.borrow() {
                    suite.hide();
                }
                crate::services::mmr::GAME_GENERATION
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                info!("BG game started (game_id={})", game_id);
                self.bg_active.set(true);
                self.update_odds_gate();

                // Reset control bar to default (no guide visible until user toggles)
                self.control_bar.reset_to_default();

                if self.hs_running.get() {
                    info!("Showing overlay for BG game");
                    self.overlay.show();
                    self.control_bar.show();
                }

                // Reset odds panel for the new game
                if let Ok(mut vm) = self.odds_viewmodel.write() {
                    vm.on_game_started();
                }
                if self.hs_running.get() {
                    self.odds_window.show();
                }
            }
            GameCommand::Ended => {
                crate::services::mmr::GAME_END_GENERATION
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                info!("BG game ended - hiding overlay");
                self.bg_active.set(false);
                self.update_odds_gate();
                self.overlay.hide();
                self.control_bar.hide();

                // Hide all game-related UI
                self.opponent_popup.hide();
                self.opponent_list.hide();
                self.opponent_list.clear();
                self.hero_window.hide();
                if let Ok(mut vm) = self.hero_viewmodel.write() {
                    vm.clear();
                }
                self.composition_window.hide();
                self.odds_window.hide();
                if let Ok(mut vm) = self.odds_viewmodel.write() {
                    vm.on_game_ended();
                }
            }
            GameCommand::CatchupComplete {
                turn,
                is_game_active,
                game_id,
            } => {
                info!(
                    "Catchup complete: turn={}, game_active={}, game_id={:?}",
                    turn, is_game_active, game_id
                );
                self.caught_up.set(true);

                if *is_game_active {
                    self.bg_active.set(true);
                    // Reopen the odds panel's overlay gate: CatchupComplete
                    // is the only place bg_active becomes true on a mid-game
                    // restart, and without this the gate stayed closed for
                    // the whole session (Bug 3).
                    self.update_odds_gate();
                    self.control_bar.reset_to_default();

                    if self.hs_running.get() {
                        info!("Mid-game start detected - showing overlay");
                        self.overlay.show();
                        self.control_bar.show();
                    }

                    // Mid-game start: set odds phase without assuming combat
                    if let Ok(mut vm) = self.odds_viewmodel.write() {
                        vm.on_game_started();
                    }
                    if self.hs_running.get() {
                        self.odds_window.show();
                    }
                }
            }
            GameCommand::HeroSelectionStarted => {
                // Every game opens with hero selection: a reliable "new
                // lobby" signal for the MMR list.
                crate::services::mmr::GAME_GENERATION
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                info!("BG hero selection started");
            }
            GameCommand::TurnChanged(_) => {
                // Handled by GameViewModel::handle_message
            }
            GameCommand::CombatStarted => {
                if let Ok(mut vm) = self.odds_viewmodel.write() {
                    vm.on_combat_started();
                }
            }
            GameCommand::RecruitStarted => {
                // GameState flip: nothing for the odds panel — its stale-dim
                // state must wait until the player stops watching the combat
                // (WatchedCombatEnded, the PowerTaskList flip).
                //
                // Safety net for mid-game tracker restarts: if the game start
                // was missed (catch-up finished before Hearthstone's window
                // was found), a recruit phase proves a game is on.
                if self.caught_up.get() && !self.bg_active.get() {
                    info!("Recruit phase while no game was active - showing game panels");
                    self.bg_active.set(true);
                    self.update_odds_gate();
                    if let Ok(mut vm) = self.odds_viewmodel.write() {
                        vm.on_game_started();
                    }
                    if self.hs_running.get() {
                        self.show_game_panels();
                    }
                }
            }
            GameCommand::WatchedCombatEnded => {
                if let Ok(mut vm) = self.odds_viewmodel.write() {
                    vm.on_watched_combat_ended();
                }
            }
        }
    }

    /// Handle combat odds commands.
    fn handle_odds(&self, cmd: &OddsCommand) {
        match cmd {
            OddsCommand::Computed {
                opponent_name,
                win_pct,
                tie_pct,
                loss_pct,
                sims,
            } => {
                info!(
                    "UI: Odds computed vs {}: W {:.1}% / T {:.1}% / L {:.1}% ({} sims)",
                    opponent_name, win_pct, tie_pct, loss_pct, sims
                );
                if let Ok(mut vm) = self.odds_viewmodel.write() {
                    vm.set_result(opponent_name, *win_pct, *tie_pct, *loss_pct, *sims);
                }
            }
            OddsCommand::TransientFailed { .. } => {
                // Silent hide for transient sidecar/mapper failures (ticket 05)
                debug!("UI: Odds transient failure - hiding panel for this combat");
                if let Ok(mut vm) = self.odds_viewmodel.write() {
                    vm.set_transient_failed();
                }
                self.odds_window.hide();
            }
            OddsCommand::SetupFailed { message } => {
                // Surfaced once, not once per combat: skip duplicates.
                if let Ok(vm) = self.odds_viewmodel.read()
                    && vm.is_setup_error()
                {
                    return;
                }
                warn!("UI: Odds setup failure: {}", message);
                if let Ok(mut vm) = self.odds_viewmodel.write() {
                    vm.set_setup_error(message);
                }
            }
        }
    }

    /// Handle opponent tracking commands.
    fn handle_opponent(&self, cmd: &OpponentCommand) {
        match cmd {
            OpponentCommand::ListUpdated {
                player_numbers,
                player_names,
            } => {
                debug!("Opponent list updated: {:?}", player_numbers);

                let opponents: Vec<OpponentInfo> = player_numbers
                    .iter()
                    .enumerate()
                    .map(|(idx, &player_num)| {
                        let name = player_names
                            .get(&player_num)
                            .cloned()
                            .unwrap_or_else(|| format!("Player {}", player_num));

                        let has_snapshot =
                            self.opponent_boards.current_snapshot(player_num).is_some();

                        OpponentInfo {
                            player_number: player_num,
                            display_name: name,
                            hero_card_id: None,
                            has_snapshot,
                            leaderboard_place: (idx + 1) as i32,
                            is_eliminated: false,
                        }
                    })
                    .collect();

                self.opponent_list.update_opponents(opponents);

                if !player_numbers.is_empty() && self.bg_active.get() {
                    self.opponent_list.show();
                }
            }
            OpponentCommand::HoverEnter {
                player_id,
                cursor_x,
                cursor_y,
            } => {
                debug!(
                    "Hover enter event: player {} at ({}, {})",
                    player_id, cursor_x, cursor_y
                );
            }
            OpponentCommand::HoverLeave => {
                debug!("Hover leave event");
            }
        }
    }

    /// Handle composition guide commands.
    fn handle_composition(&self, cmd: &CompositionCommand) {
        match cmd {
            CompositionCommand::GuidesLoaded { guides } => {
                info!("UI: Composition guides loaded ({} entries)", guides.len());
                if let Ok(mut vm) = self.composition_viewmodel.write() {
                    vm.set_guides(guides.clone());
                }
            }
            CompositionCommand::LoadError { message } => {
                warn!("UI: Composition guides error: {}", message);
                if let Ok(mut vm) = self.composition_viewmodel.write() {
                    vm.set_error(message.clone());
                }
            }
            CompositionCommand::ToggleVisibility => {
                if let Ok(mut vm) = self.composition_viewmodel.write() {
                    vm.toggle_visibility();
                }
            }
            CompositionCommand::ToggleExpanded { id } => {
                if let Ok(mut vm) = self.composition_viewmodel.write() {
                    vm.toggle_expanded(*id);
                }
            }
        }
    }

    /// Get whether Hearthstone is currently running.
    pub fn is_hs_running(&self) -> bool {
        self.hs_running.get()
    }

    /// Update the odds viewmodel's overlay gate (Hearthstone running AND BG
    /// game active). Called from every place that sets `hs_running`/`bg_active`
    /// so the panel's visibility polling uses one consistent gate (Fix 5).
    fn update_odds_gate(&self) {
        let overlay_visible = self.hs_running.get() && self.bg_active.get();
        if let Ok(mut vm) = self.odds_viewmodel.write() {
            vm.set_overlay_visible(overlay_visible);
        }
    }

    /// Get whether a BG game is currently active.
    pub fn is_bg_active(&self) -> bool {
        self.bg_active.get()
    }

    /// Get access to the opponent list window (for polling timers).
    pub fn opponent_list(&self) -> &Rc<OpponentListWindow> {
        &self.opponent_list
    }

    /// Get access to the opponent popup (for polling timers).
    pub fn opponent_popup(&self) -> &Rc<OpponentBoardPopup> {
        &self.opponent_popup
    }

    /// Get access to the control bar (for polling timers).
    pub fn control_bar(&self) -> &Rc<ControlBarWindow> {
        &self.control_bar
    }

    /// Get access to the hero window (for polling timers).
    pub fn hero_window(&self) -> &Rc<HeroPickingWindow> {
        &self.hero_window
    }

    /// Get access to the composition window (for polling timers).
    pub fn composition_window(&self) -> &Rc<CompositionGuidesWindow> {
        &self.composition_window
    }

    /// Get access to the odds window (for polling timers / tests).
    pub fn odds_window(&self) -> &Rc<OddsPanelWindow> {
        &self.odds_window
    }
}


/// Whether Hearthstone is running, as last reported by the window detector.
static GAME_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Whether Hearthstone has been seen running since the tracker started
/// (if you start the tracker first, it waits for the game).
static GAME_SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Seconds Hearthstone must stay closed before the tracker quits (so a
/// game restart doesn't take the tracker down with it).
const QUIT_AFTER_GAME_CLOSED_SECS: u32 = 15;

/// Quits the tracker if Hearthstone is still closed after a grace period.
/// Opt-in with `BGT_QUIT_WITH_GAME=1` (off by default so the PenguinStone Hub
/// stays open between sessions). On by default when the game was started with
/// `--launch`; `BGT_QUIT_WITH_GAME=0` turns that off.
fn schedule_quit_if_game_stays_closed() {
    let quit = std::env::var("BGT_QUIT_WITH_GAME")
        .map_or_else(|_| crate::services::game_launch::launched(), |v| v == "1");
    if !quit
        || !GAME_SEEN.load(std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    gtk4::glib::timeout_add_seconds_local_once(QUIT_AFTER_GAME_CLOSED_SECS, move || {
        if GAME_RUNNING.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        info!("Hearthstone has been closed for {}s - quitting", QUIT_AFTER_GAME_CLOSED_SECS);
        if let Some(app) = gtk4::gio::Application::default() {
            use gtk4::prelude::ApplicationExt;
            app.quit();
        } else {
            std::process::exit(0);
        }
    });
}
