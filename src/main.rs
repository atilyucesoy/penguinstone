//! Battlegrounds Tracker - Main Entry Point
//!
//! A native Linux application for tracking Hearthstone Battlegrounds games.
//!
//! Architecture:
//! - GTK4 runs on the main thread (owns the glib main loop)
//! - Tokio runtime runs on a background thread for async log processing
//! - UI updates are sent via async-channel from tokio to GTK4

use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use gtk4::glib;
use gtk4::prelude::*;
use tracing::{debug, info, warn};

use std::sync::atomic::{AtomicU64, Ordering};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use penguinstone::LogEvent;
use penguinstone::controller::{GameController, StateChange};
use penguinstone::core::game_state::GameState;
use penguinstone::data::cards::CardDatabase;
use penguinstone::data::config::Config;
use penguinstone::services::api::hsreplay::HSReplayClient;
use penguinstone::services::card_art::CardArtService;
use penguinstone::services::log_parser::{HeroChoice, LogParser};
use penguinstone::services::log_watcher::LogWatcher;

use penguinstone::services::game_id::{
    generate_game_id, get_current_date, parse_game_id_from_log_timestamp,
};
use penguinstone::services::opponent_board::{
    OpponentBoards, record_opponent_board, resolve_hero_display,
};
use penguinstone::services::sim_mapper::{
    DEFAULT_SIMS, build_battle_input, is_dispatch_ready, sim_input_summary,
};
use penguinstone::services::simulator::SimulatorService;
use penguinstone::services::window_detector::{
    WindowDetector, WindowDetectorEvent, is_hearthstone_running,
};
use penguinstone::ui::panels::hero_picking_window::HeroPickingWindow;
use penguinstone::ui::panels::opponent_board_popup::OpponentBoardPopup;
use penguinstone::ui::panels::opponent_list::OpponentListWindow;
// Note: TurnCounterPanel is no longer used - turn counter moved to ControlBarWindow
use penguinstone::ui::panels::control_bar::{ActiveGuide, ControlBarWindow};
use penguinstone::ui::panels::odds_panel::OddsPanelWindow;
use penguinstone::ui::theme;
use penguinstone::ui::{
    BgTrackerApp, CompositionCommand, CompositionGuidesViewModel, ConstructedCommand,
    ConstructedOverlaySuite, ConstructedUiAction, GameCommand, GameViewModel, HeroPickingCommand,
    HeroPickingViewModel, OddsCommand, OddsViewModel, OpponentCommand, OverlayManager,
    PanelContainer, UiCommand, UiMessageHandler, WindowCommand,
};
// Type alias for backward compatibility
use penguinstone::ui::UiMessage;
use std::sync::RwLock;

/// Handle to the persistent simulator sidecar, shared by all combat-phase
/// simulation tasks. Locks are only held while issuing work to the sidecar;
/// nothing else holds the guard across an await.
async fn run_simulation_task(
    simulator: Arc<tokio::sync::Mutex<SimulatorService>>,
    input: serde_json::Value,
    opponent_name: String,
    ui_tx: async_channel::Sender<UiMessage>,
    generation: u64,
    latest_odds_generation: Arc<AtomicU64>,
) {
    let outcome = {
        let mut sidecar = simulator.lock().await;
        sidecar.simulate(input, DEFAULT_SIMS).await
    };
    match outcome {
        Ok(o) => {
            if !odds_result_is_current(generation, &latest_odds_generation) {
                // Superseded id: a newer snapshot was dispatched after this
                // one; only the latest result may update the viewmodel.
                debug!("Odds result generation {generation} superseded — not showing");
                return;
            }
            info!(
                "Combat odds vs {}: W {:.1}% / T {:.1}% / L {:.1}% ({} sims)",
                opponent_name, o.won_percent, o.tied_percent, o.lost_percent, DEFAULT_SIMS
            );
            let _ = ui_tx.send_blocking(UiCommand::Odds(OddsCommand::Computed {
                opponent_name,
                win_pct: o.won_percent,
                tie_pct: o.tied_percent,
                loss_pct: o.lost_percent,
                sims: DEFAULT_SIMS,
            }));
        }
        Err(e) => {
            // Setup failures (no node / unusable sidecar) surface a visible
            // message; transient failures hide the panel silently for this
            // combat (tickets 03/05 error policy).
            if e.is_setup_failure() {
                warn!("Odds setup failure: {e}");
                let _ = ui_tx.send_blocking(UiCommand::Odds(OddsCommand::SetupFailed {
                    message: penguinstone::i18n::tr("Install Node.js for combat odds").to_string(),
                }));
            } else {
                warn!("Skipping combat simulation vs {opponent_name}: {e}");
                let _ = ui_tx.send_blocking(UiCommand::Odds(OddsCommand::TransientFailed {
                    opponent_name,
                }));
            }
        }
    }
}

/// Should this completed simulation still deliver its result to the
/// viewmodel? Only the NEWEST dispatch (highest generation) may: a later
/// dispatch always carries a fresher snapshot, so a superseded result is
/// dropped instead of overwriting newer odds (ACC2 stale-id guard).
#[must_use]
fn odds_result_is_current(generation: u64, latest: &AtomicU64) -> bool {
    latest.load(Ordering::SeqCst) == generation
}

/// How long after a failed combat-simulation snapshot attempt to wait
/// before retrying. In Hearthstone Power.log, `GameState.DebugPrintPower()`
/// resolves combat and emits `RecruitStarted` (~550ms after combat start),
/// while the opponent's `PLAYER_ID` & combat minions arrive ~200ms after
/// combat start. Short retries (250ms / 250ms / 400ms) ensure we capture
/// the board cleanly BEFORE `GameState` flips back to Recruit.
const COMBAT_SIM_RETRY_DELAYS: [Duration; 3] = [
    Duration::from_millis(250),
    Duration::from_millis(250),
    Duration::from_millis(400),
];

/// A combat simulation whose snapshot failed at combat start because the
/// opponent's state was incomplete (see [`COMBAT_SIM_RETRY_DELAYS`]).
///
/// Retried on a short timer by the log-processing loop, which exclusively
/// owns the `GameState` — so each retry re-reads the *current* state with
/// no locks or stale snapshots involved.
struct PendingCombatSim {
    /// Opponent player number the simulation is waiting to resolve.
    opponent_id: i32,
    /// Battlegrounds turn the combat started in (for log context).
    turn: u32,
    /// Number of retry attempts that already failed (the initial snapshot
    /// attempt at combat start is not counted).
    failed_retries: u32,
    /// When the next retry should fire.
    next_retry_at: Instant,
}

/// Outcome of one pending-combat-simulation retry attempt.
#[derive(Debug)]
enum CombatSimAttempt {
    /// Input resolved — dispatch the simulation task and clear the pending
    /// entry.
    Dispatch(serde_json::Value, String),
    /// Still unresolved — try again after this delay.
    RetryIn(Duration),
    /// Retry schedule exhausted — hide the odds panel and clear the
    /// pending entry.
    GiveUp,
}

/// Dispatch one odds simulation task with a fresh dispatch generation
/// (used by combat start, pending retries, and mid-combat reruns).
/// The generation-based stale guard guarantees only the newest dispatched
/// odds result can reach the viewmodel.
fn dispatch_odds_sim(
    wiring: &mut CombatSimWiring,
    battle_input: serde_json::Value,
    opponent_name: String,
    ui_tx: &async_channel::Sender<UiMessage>,
) {
    let generation = wiring.next_odds_generation();
    tokio::spawn(run_simulation_task(
        Arc::clone(&wiring.simulator),
        battle_input,
        opponent_name,
        ui_tx.clone(),
        generation,
        Arc::clone(&wiring.latest_odds_generation),
    ));
}

impl CombatSimWiring {
    /// Define and return the next odds dispatch generation.
    fn next_odds_generation(&self) -> u64 {
        let next = self.latest_odds_generation.load(Ordering::SeqCst) + 1;
        self.latest_odds_generation.store(next, Ordering::SeqCst);
        next
    }
}

/// Resolve the tracker's data directory (XDG data dir, falling back to
/// `~/.local/share/battlegrounds-tracker`), where the opponent-board
/// SQLite store lives.
fn tracker_data_dir() -> PathBuf {
    directories::ProjectDirs::from("net", "hsreplay", "battlegrounds-tracker")
        .map(|dirs| dirs.data_dir().to_path_buf())
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/home".into());
            PathBuf::from(home).join(".local/share/battlegrounds-tracker")
        })
}

/// Wiring for combat-odds dispatch: the persistent simulator sidecar plus
/// any simulation currently awaiting a snapshot retry (see
/// [`PendingCombatSim`]). Passed through `process_and_dispatch` and serviced
/// by the log-processing loop between log lines.
struct CombatSimWiring {
    /// Persistent simulator sidecar, shared by all combat simulations.
    simulator: Arc<tokio::sync::Mutex<SimulatorService>>,
    /// Simulation pending a retry, if any.
    pending: Option<PendingCombatSim>,
    /// Current tracker game id (set on `GameStarted`, cleared on
    /// `GameEnded`) — used to key opponent-board captures.
    game_id: Option<String>,
    /// Log-derived opponent board memory with SQLite write-through.
    boards: Arc<OpponentBoards>,
    /// Mid-combat odds reruns enabled (config switch, ACC2). The controller
    /// still emits `OddsRerun` triggers with its own copy of the switch;
    /// this is the dispatcher-side double gate.
    reruns_enabled: bool,
    /// Monotonic generation of odds dispatches; each dispatch increments it,
    /// and only the newest generation's result reaches the viewmodel
    /// (stale-id guard — two overlapping ids never mix in the panel).
    latest_odds_generation: Arc<AtomicU64>,
}

/// Outcome of a catch-up snapshot capture attempt.
enum CatchupSnapshotOutcome {
    /// Snapshot extractable and recorded (or no game id was set — nothing
    /// further can be done for this attempt either way).
    Captured,
    /// Board not buildable from the historical state yet; the caller may
    /// retry on later catch-up events.
    Incomplete(String),
}

/// Capture the opponent's board snapshot for one replayed catch-up combat
/// into `OpponentBoards`. No simulation, no UI combat flip — this is the
/// catch-up variant of the live combat-start routing.
fn try_catchup_snapshot(
    state: &GameState,
    wiring: &CombatSimWiring,
    opponent_id: i32,
    turn: u32,
) -> CatchupSnapshotOutcome {
    match build_battle_input(state, Some(opponent_id)) {
        Ok(battle_input) => {
            if let Some(game_id) = wiring.game_id.as_deref() {
                record_opponent_board(&wiring.boards, &battle_input, game_id, opponent_id, turn);
                info!("Catchup opponent board captured vs {opponent_id} (turn {turn})");
                CatchupSnapshotOutcome::Captured
            } else {
                // Unrecordable (no game id yet) — keep the capture pending so
                // later attempts can still record it (Bug 1: this used to
                // return Captured, silently dropping the snapshot).
                debug!(
                    "No game_id during catchup — opponent board for player {opponent_id} deferred"
                );
                CatchupSnapshotOutcome::Incomplete("no game_id".to_string())
            }
        }
        Err(e) => CatchupSnapshotOutcome::Incomplete(e.to_string()),
    }
}

/// Retry every pending deferred catch-up snapshot capture against the given
/// (refreshed) game state. Successful captures are removed from the pending
/// list; incomplete ones stay deferred until a later attempt succeeds.
pub(crate) fn retry_deferred_catchup_captures(
    state: &GameState,
    wiring: &CombatSimWiring,
    deferred: &mut Vec<(i32, u32)>,
) {
    deferred.retain(|(opponent_id, turn)| {
        !matches!(
            try_catchup_snapshot(state, wiring, *opponent_id, *turn),
            CatchupSnapshotOutcome::Captured
        )
    });
}

/// Final capture pass at catch-up completion: attempt every still-pending
/// deferred snapshot once against the fully reconstructed post-catchup state.
/// By then every opponent's player number and hero are resolved, so each
/// pending capture should be fulfillable; unresolved ones are logged loudly.
pub(crate) fn fulfill_pending_catchup_captures(
    state: &GameState,
    wiring: &CombatSimWiring,
    deferred: &[(i32, u32)],
) -> usize {
    let mut captured = 0;
    for &(opponent_id, turn) in deferred {
        match try_catchup_snapshot(state, wiring, opponent_id, turn) {
            CatchupSnapshotOutcome::Captured => {
                captured += 1;
                info!(
                    "CatchupComplete: fulfilled pending opponent board snapshot vs {opponent_id} (turn {turn})"
                );
            }
            CatchupSnapshotOutcome::Incomplete(e) => {
                warn!(
                    "CatchupComplete: opponent board snapshot vs {opponent_id} (turn {turn}) still incomplete: {e}"
                );
            }
        }
    }
    captured
}

/// Run one retry attempt for a pending combat simulation.
///
/// Rebuilds the battle input from the *current* game state (fresh per
/// attempt — the log loop keeps processing lines between attempts). Pure
/// w.r.t. the pending entry: the caller performs the dispatch/hide side
/// effects so tests can drive [`attempt_pending_combat_sim`] with mocked
/// services.
fn attempt_pending_combat_sim(pending: &PendingCombatSim, state: &GameState) -> CombatSimAttempt {
    let opponent_name = |state: &GameState| {
        // Ghost-aware: a dead opponent's row carries the Kel'Thuzad
        // ghost hero; prefer the original player row's real name so the
        // combat-odds panel reads "vs <real hero>".
        state
            .display_name_for(pending.opponent_id)
            .unwrap_or_else(|| format!("player {}", pending.opponent_id))
    };
    let tomorrow = || {
        COMBAT_SIM_RETRY_DELAYS
            .get(pending.failed_retries as usize + 1)
            .copied()
    };
    match build_battle_input(state, Some(pending.opponent_id)) {
        Ok(battle_input) if is_dispatch_ready(&battle_input) => {
            CombatSimAttempt::Dispatch(battle_input, opponent_name(state))
        }
        // Snapshot resolves but is structurally incomplete: half of the
        // boards mid-scrub, one side empty. Keep retrying while the budget
        // lasts — the LAST attempt ships whatever exists.
        Ok(incomplete_input) => {
            if let Some(delay) = tomorrow() {
                debug!(
                    "Combat simulation retry {} incomplete (turn {}): {} — retrying in {delay:?}",
                    pending.failed_retries + 1,
                    pending.turn,
                    sim_input_summary(&incomplete_input),
                );
                CombatSimAttempt::RetryIn(delay)
            } else {
                debug!(
                    "Combat simulation: retry budget exhausted with incomplete input (turn {}) — shipping it anyway: {}",
                    pending.turn,
                    sim_input_summary(&incomplete_input),
                );
                CombatSimAttempt::Dispatch(incomplete_input, opponent_name(state))
            }
        }
        Err(e) => match tomorrow() {
            Some(delay) => {
                debug!(
                    "Combat simulation retry {} failed (turn {}): {e} — retrying in {delay:?}",
                    pending.failed_retries + 1,
                    pending.turn
                );
                CombatSimAttempt::RetryIn(delay)
            }
            None => {
                debug!(
                    "Combat simulation unresolved after {} attempts (turn {}): {e} — hiding odds panel for this combat",
                    pending.failed_retries + 2,
                    pending.turn
                );
                CombatSimAttempt::GiveUp
            }
        },
    }
}

/// Perform the side effects one pending-combat-simulation attempt decides:
/// dispatch the simulation task, reschedule the next retry, or fall through
/// to the transient-hide path once the schedule is exhausted.
fn service_pending_combat_sim(
    wiring: &mut CombatSimWiring,
    state: &GameState,
    ui_tx: &async_channel::Sender<UiMessage>,
) {
    // Take the pending entry out so the mutation-heavy arms are free of the
    // `&mut wiring.pending` borrow; it is put back (or replaced with None)
    // in every arm. The generation is only bumped on Dispatch — a RetryIn
    // must NOT invalidate a possibly-still-latest prior dispatch.
    let Some(p) = wiring.pending.take() else {
        return;
    };
    match attempt_pending_combat_sim(&p, state) {
        CombatSimAttempt::Dispatch(battle_input, opponent_name) => {
            info!(
                "Dispatching combat simulation vs {} (turn {}, retry {})",
                opponent_name,
                p.turn,
                p.failed_retries + 1
            );
            debug!(
                "Combat sim input vs {}: {}",
                opponent_name,
                sim_input_summary(&battle_input)
            );
            tokio::spawn(run_simulation_task(
                Arc::clone(&wiring.simulator),
                battle_input.clone(),
                opponent_name.clone(),
                ui_tx.clone(),
                wiring.next_odds_generation(),
                Arc::clone(&wiring.latest_odds_generation),
            ));
            // Same reuse point as the combat-start path: whatever the
            // simulator finally dispatched also feeds the opponent memory.
            if let Some(game_id) = wiring.game_id.as_deref() {
                record_opponent_board(
                    &wiring.boards,
                    &battle_input,
                    game_id,
                    p.opponent_id,
                    p.turn,
                );
            }
        }
        CombatSimAttempt::RetryIn(delay) => {
            wiring.pending = Some(PendingCombatSim {
                failed_retries: p.failed_retries + 1,
                next_retry_at: Instant::now() + delay,
                ..p
            });
        }
        CombatSimAttempt::GiveUp => {
            let _ = ui_tx.send_blocking(UiCommand::Odds(OddsCommand::TransientFailed {
                opponent_name: String::new(),
            }));
        }
    }
}

fn main() -> glib::ExitCode {
    // `--launch <command>`: start the game from here, so its memory can be read.
    // First of all, while the environment is still the user's.
    let launch = penguinstone::services::game_launch::command_from_args(std::env::args_os());
    if let Some(command) = &launch
        && let Err(e) = penguinstone::services::game_launch::start(command)
    {
        eprintln!("{e}");
        return glib::ExitCode::FAILURE;
    }
    // Options after `--launch` belong to the game's launcher, not to us.
    let own_args: Vec<String> = std::env::args_os()
        .take_while(|a| a != "--launch")
        .map(|a| a.to_string_lossy().into_owned())
        .collect();

    // `--preview[=bg|std|arena]`: launch directly into Overlay Preview Mode (no Hearthstone needed).
    for arg in own_args.iter().skip(1) {
        if arg == "--preview" || arg == "--preview=bg" {
            penguinstone::ui::preview::request_preview(
                penguinstone::ui::preview::PreviewMode::Battlegrounds,
            );
        } else if arg == "--preview=std" || arg == "--preview=standard" {
            penguinstone::ui::preview::request_preview(
                penguinstone::ui::preview::PreviewMode::Standard,
            );
        } else if arg == "--preview=arena" {
            penguinstone::ui::preview::request_preview(
                penguinstone::ui::preview::PreviewMode::Arena,
            );
        } else if arg == "--preview=redraft" {
            penguinstone::ui::preview::request_preview(
                penguinstone::ui::preview::PreviewMode::ArenaRedraftCut,
            );
        }
    }

    // `--doctor [--fix]`: diagnose (and optionally patch) Wine prefix, log.config,
    // client.config (10 MB cap fix), and ptrace permissions, then exit.
    if own_args.iter().any(|a| a == "--doctor") {
        let apply_fix = own_args.iter().any(|a| a == "--fix");
        let log_path = LogWatcher::default_log_path();
        let base_logs = log_path.parent().and_then(|p| {
            if p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("Hearthstone_"))
            {
                p.parent()
            } else {
                Some(p)
            }
        });
        let report = penguinstone::services::hs_setup::run_doctor(base_logs, apply_fix);
        print!("{}", report.format_pretty());
        return glib::ExitCode::SUCCESS;
    }

    // `--memory-probe`: check that the game's memory can be read, then exit.
    if own_args.iter().any(|a| a == "--memory-probe") {
        let code = penguinstone::services::hs_memory::probe();
        return if code == 0 { glib::ExitCode::SUCCESS } else { glib::ExitCode::FAILURE };
    }

    // GNOME has no layer-shell: run the UI under XWayland so the overlay
    // can be placed above the game. Must happen before any thread starts.
    // SAFETY: first statement of main, single-threaded.
    unsafe { penguinstone::ui::layer::select_gdk_backend() };

    penguinstone::i18n::init(penguinstone::ui::user_layout::language().as_deref());

    // One tracker at a time. A restart waits for the old copy to let go;
    // starting it again while it runs just exits.
    let _instance_lock = match single_instance_lock() {
        Some(l) => l,
        None => {
            eprintln!("PenguinStone is already running.");
            let _ = std::process::Command::new("notify-send")
                .args(["--app-name=PenguinStone", "PenguinStone", penguinstone::i18n::tr("Already running.")])
                .spawn();
            return glib::ExitCode::SUCCESS;
        }
    };

    // Initialize logging to both stdout and file
    // Use ~/bglnx-tracker/logs/ so the log path is predictable regardless of CWD (e.g. AppImage)
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home".into());
    let logs_dir = PathBuf::from(home).join("bglnx-tracker").join("logs");
    if !logs_dir.exists() {
        let _ = std::fs::create_dir_all(&logs_dir);
    }

    // Keep the previous run's log, so a problem isn't wiped by the next start.
    let _ = std::fs::rename(logs_dir.join("tracker.log"), logs_dir.join("tracker.log.1"));
    let log_file = File::create(logs_dir.join("tracker.log")).expect("Failed to create log file");

    // Create a layer for stdout
    let stdout_layer = tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_thread_ids(false)
        .with_file(false)
        .with_line_number(false)
        .with_writer(std::io::stdout);

    // Create a layer for the log file
    let file_layer = tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_thread_ids(false)
        .with_file(false)
        .with_line_number(false)
        .with_ansi(false) // No ANSI colors in file
        .with_writer(log_file);

    tracing_subscriber::registry()
        .with(tracing_subscriber::filter::LevelFilter::DEBUG)
        .with(stdout_layer)
        .with(file_layer)
        .init();

    use std::cell::RefCell;
    use std::rc::Rc;

    info!("PenguinStone starting (Battlegrounds + Constructed)...");

    // Opponent board memory (SQLite write-through, in-memory fallback) plus
    // the card-art fetch/cache service — created once, shared between the
    // log loop (writer) and the UI popup (reader).
    let opponent_boards = OpponentBoards::open_shared(&tracker_data_dir().join("tracker.db"));
    let card_art = Arc::new(CardArtService::new());

    // Determine log path from args or use default
    let log_path = own_args
        .get(1)
        .filter(|a| !a.starts_with('-'))
        .map(PathBuf::from)
        .unwrap_or_else(LogWatcher::default_log_path);

    // Ensure [Power] + [Decks] in log.config AND FileSizeLimit.Int=-1 in client.config
    let hub_logs_dir: Option<PathBuf> = log_path.parent().and_then(|p| {
        if p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("Hearthstone_"))
        {
            p.parent().map(std::path::Path::to_path_buf)
        } else {
            Some(p.to_path_buf())
        }
    });
    if let Some(ref base_logs) = hub_logs_dir {
        penguinstone::services::hs_setup::ensure_hearthstone_logging_for_logs_dir(base_logs);
    }

    info!("Will watch log file: {:?}", log_path);
    info!(
        "Panel size: {} (GDK_SCALE={:?}, GDK_BACKEND={:?})",
        penguinstone::ui::layer::scale_source().unwrap_or("not set (not GNOME/X11)"),
        std::env::var("GDK_SCALE").ok(),
        std::env::var("GDK_BACKEND").ok()
    );

    // Load configuration
    let _config = Config::load();
    info!("Config loaded");

    // Create shared viewmodels
    let viewmodel = Arc::new(GameViewModel::new());
    let hero_picking_viewmodel = Arc::new(RwLock::new(HeroPickingViewModel::new()));
    let composition_viewmodel = Arc::new(RwLock::new(CompositionGuidesViewModel::new()));

    // Create async channel for UI updates
    let (tx, rx) = penguinstone::ui::viewmodel::create_ui_channel();
    // Interactive Constructed UI -> background tracker actions (secret toggle, deck paste)
    let (constructed_action_tx, constructed_action_rx) =
        tokio::sync::mpsc::unbounded_channel::<ConstructedUiAction>();

    // Clone tx for window detector and composition fetch
    let window_tx = tx.clone();
    let composition_tx = tx.clone();

    // Shared "Hearthstone running" flag: set by the window detector thread
    // (HearthstoneRunning/Stopped), checked by the combat-sim retry loop so
    // pending retries can never dispatch without the game running (Fix 5).
    let hs_running_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hs_running_for_hub = Arc::clone(&hs_running_flag);

    // Clone the shared board memory for the log loop (the UI keeps its own
    // Arc for the popup's hover reads).
    let boards_for_log = Arc::clone(&opponent_boards);

    // Spawn tokio runtime on a background thread
    let _bg_thread = thread::spawn(move || {
        // Create a new tokio runtime for this thread
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("Failed to create tokio runtime");

        rt.block_on(async move {
            // Spawn window detector as independent task
            let window_detector = WindowDetector::new();
            let window_rx = window_detector.watch();

            // Forward window detector events to UI channel (runs independently)
            let window_tx_clone = window_tx.clone();
            let hs_running_flag = Arc::clone(&hs_running_flag);
            let hs_running_for_log = Arc::clone(&hs_running_flag);
            let window_forwarder = tokio::spawn(async move {
                while let Ok(event) = window_rx.recv().await {
                    let ui_message = match event {
                        WindowDetectorEvent::HearthstoneRunning => {
                            hs_running_flag.store(true, std::sync::atomic::Ordering::SeqCst);
                            UiCommand::Window(WindowCommand::HearthstoneRunning)
                        }
                        WindowDetectorEvent::HearthstoneStopped => {
                            hs_running_flag.store(false, std::sync::atomic::Ordering::SeqCst);
                            UiCommand::Window(WindowCommand::HearthstoneStopped)
                        }
                        WindowDetectorEvent::GeometryChanged(geometry) => {
                            UiCommand::Window(WindowCommand::GeometryChanged(geometry))
                        }
                        WindowDetectorEvent::GeometryLost => {
                            UiCommand::Window(WindowCommand::GeometryLost)
                        }
                    };
                    if window_tx_clone.send(ui_message).await.is_err() {
                        break; // UI channel closed
                    }
                }
                debug!("Window detector forwarding loop ended");
            });

            // Fetch composition guides at startup (one-shot, no retry)
            let composition_fetcher = tokio::spawn(async move {
                info!("Fetching composition guides from HSReplay...");
                let client = HSReplayClient::new();
                match client.get_composition_guides("en").await {
                    Ok(guides) => {
                        info!("Fetched {} composition guides", guides.len());
                        let _ = composition_tx
                            .send(UiCommand::Composition(CompositionCommand::GuidesLoaded {
                                guides,
                            }))
                            .await;
                    }
                    Err(e) => {
                        warn!("Failed to fetch composition guides: {}", e);
                        let _ = composition_tx
                            .send(UiCommand::Composition(CompositionCommand::LoadError {
                                message: e.to_string(),
                            }))
                            .await;
                    }
                }
            });

            // Run log watcher as independent task
            let log_watcher = tokio::spawn(async move {
                if let Err(e) = run_log_watcher(
                    log_path,
                    tx,
                    hs_running_for_log,
                    boards_for_log,
                    constructed_action_rx,
                )
                .await
                {
                    warn!("Log watcher error: {}", e);
                }
            });

            // Wait for all tasks to complete (composition fetch finishes quickly, others run indefinitely)
            let (window_result, composition_result, log_result) =
                tokio::join!(window_forwarder, composition_fetcher, log_watcher);
            if let Err(e) = window_result {
                warn!("Window forwarder task panicked: {}", e);
            }
            if let Err(e) = composition_result {
                warn!("Composition fetcher task panicked: {}", e);
            }
            if let Err(e) = log_result {
                warn!("Log watcher task panicked: {}", e);
            }
            debug!("Background tasks ended");
        });
    });

    // Create and run the GTK4 application
    let app = BgTrackerApp::new();

    // Clone viewmodel for startup handler
    let startup_viewmodel = Arc::clone(&viewmodel);

    // Store the hold guard to keep the application alive
    // Using a thread-local because the guard needs to live for the app's lifetime
    thread_local! {
        static HOLD_GUARD: std::cell::RefCell<Option<gtk4::gio::ApplicationHoldGuard>> =
            const { std::cell::RefCell::new(None) };
    }

    app.connect_startup(move |gtk_app| {
        info!("GTK4 application startup");
        // Load global theme CSS first (provides consistent base styling)
        if let Some(display) = gtk4::gdk::Display::default() {
            theme::load_global_theme(&display);
        }
        // Load additional CSS for panels
        load_panel_css();
        // Viewmodel is ready
        debug!("Viewmodel initialized: turn={}", startup_viewmodel.turn());

        // Keep the application running even when no windows are open.
        // This is essential for our use case where the overlay is hidden
        // when Hearthstone is not running, but we still want to monitor
        // for when it starts.
        let guard = gtk_app.hold();
        HOLD_GUARD.with(|g| {
            *g.borrow_mut() = Some(guard);
        });
    });

    // Clone viewmodels for activate handler
    let activate_viewmodel = Arc::clone(&viewmodel);
    let activate_hero_vm = Arc::clone(&hero_picking_viewmodel);
    let activate_composition_vm = Arc::clone(&composition_viewmodel);

    app.connect_activate(move |gtk_app| {
        info!("GTK4 application activate");

        // Open the PenguinStone Hub companion window (unless suppressed with BGT_NO_HUB=1)
        let hub_window = penguinstone::ui::hub::HubWindow::new(
            gtk_app,
            Arc::clone(&hs_running_for_hub),
            hub_logs_dir.clone(),
        );
        if std::env::var("BGT_NO_HUB").map(|v| v != "1").unwrap_or(true) {
            hub_window.present();
        }
        std::mem::forget(hub_window);

        // Create overlay manager (uses destroy/recreate strategy for reliability)
        let overlay_manager = match OverlayManager::new(gtk_app) {
            Some(m) => std::rc::Rc::new(m),
            None => {
                warn!("Could not create overlay (requires Wayland). Running in headless mode.");
                return;
            }
        };

        penguinstone::services::updater::start();

        // Once an update is downloaded, restart into it at a safe moment:
        // on the Battlegrounds menu or with Hearthstone closed, never mid-game.
        {
            let app_for_update = gtk_app.clone();
            glib::timeout_add_local(std::time::Duration::from_secs(5), move || {
                use std::sync::atomic::Ordering;
                if !penguinstone::services::updater::UPDATE_READY.load(Ordering::Relaxed) {
                    return glib::ControlFlow::Continue;
                }
                let in_menu = penguinstone::services::mmr::MENU_VISIBLE.load(Ordering::Relaxed);
                let game_open = penguinstone::services::mmr::GAME_GEOMETRY
                    .lock()
                    .map(|g| g.is_some())
                    .unwrap_or(true);
                if !(in_menu || !game_open) {
                    return glib::ControlFlow::Continue;
                }
                if penguinstone::services::updater::spawn_restart() {
                    info!("Restarting into the downloaded update");
                    app_for_update.quit();
                    return glib::ControlFlow::Break;
                }
                glib::ControlFlow::Continue
            });
        }

        // Counters strip, session stats, minion list, and Timewarped Tavern overlay (they poll shared state).
        let counters_panel = penguinstone::ui::panels::counters_panel::CountersPanel::new();
        let session_panel = penguinstone::ui::panels::session_panel::SessionPanel::new();
        info!("GTK scale factor: {}", penguinstone::ui::layer::ui_scale());
        let minion_panel = penguinstone::ui::panels::minion_tiers::MinionTiersPanel::new(
            Arc::clone(&activate_composition_vm),
        );
        let timewarped_panel = penguinstone::ui::panels::timewarped_panel::TimewarpedPanel::new();
        let arena_picker = penguinstone::ui::panels::arena_picker::ArenaPickerPanel::new();
        std::mem::forget((
            counters_panel,
            session_panel,
            minion_panel,
            timewarped_panel,
            arena_picker,
        ));

        // Which in-game portrait the cursor is on (from the MMR service);
        // drives the previous-board popup further down.
        let (portrait_hover_tx, portrait_hover_rx) = async_channel::unbounded::<Option<usize>>();

        // MMR on hover: OCR the tooltip name, look it up on the 8000+ leaderboard.
        if std::env::var("BGT_MMR").map(|v| v != "0").unwrap_or(true) {
            let badge = penguinstone::ui::panels::mmr_badge::MmrBadge::new();
            let lobby = penguinstone::ui::panels::mmr_lobby::MmrLobbyPanel::new();
            let (mmr_tx, mmr_rx) = async_channel::unbounded();
            penguinstone::services::mmr::start(mmr_tx, portrait_hover_tx.clone());
            glib::spawn_future_local(async move {
                while let Ok(ev) = mmr_rx.recv().await {
                    badge.handle(&ev);
                    lobby.handle(&ev);
                }
            });
        }

        // Clone viewmodels for the child builder closure
        let builder_viewmodel = Arc::clone(&activate_viewmodel);

        // Set up the child builder that creates panel container on demand
        // Note: The turn counter is now part of the control bar window (separate interactive layer)
        // The overlay is click-through and should only contain non-interactive elements
        overlay_manager.set_child_builder(move || {
            // Create panel container (currently empty - panels are separate windows)
            let panel_container = PanelContainer::new();

            // Note: Turn counter is now in ControlBarWindow (top-right, interactive)
            // Note: Hero picking panel is a separate interactive window
            // Note: Composition guides panel is a separate interactive window

            // Keep builder_viewmodel reference alive (may be used for future overlay panels)
            let _ = &builder_viewmodel;

            // Return the container widget
            panel_container.widget().clone().upcast()
        });

        // Create hero picking window (separate interactive window, not part of overlay)
        let hero_picking_window =
            std::rc::Rc::new(HeroPickingWindow::new(Arc::clone(&activate_hero_vm)));

        // Create composition guides window (separate interactive window, not part of overlay)
        use penguinstone::ui::panels::CompositionGuidesWindow;
        let composition_window = std::rc::Rc::new(CompositionGuidesWindow::new(Arc::clone(
            &activate_composition_vm,
        )));

        // Create control bar window (turn counter + guide toggle buttons at top-right)
        let control_bar = std::rc::Rc::new(ControlBarWindow::new(Arc::clone(&activate_viewmodel)));

        // Create combat odds panel + viewmodel (bottom-right, ticket-03 spec)
        let odds_viewmodel = Arc::new(RwLock::new(OddsViewModel::new()));
        let odds_window = Rc::new(OddsPanelWindow::new(Arc::clone(&odds_viewmodel)));

        // BG-only overlay visibility state tracking
        // Overlay is only shown when BOTH conditions are true:
        // 1. Hearthstone is running (hs_running)
        // 2. A Battlegrounds game is active (bg_active)
        // This prevents the overlay from appearing in menus and non-BG game modes.
        let hs_running_initial = is_hearthstone_running();
        info!(
            "Initial state: Hearthstone {}",
            if hs_running_initial {
                "running"
            } else {
                "not running"
            }
        );
        // Overlay starts hidden - will be shown when BG game starts (via CatchupComplete or GameStarted)

        let current_geometry: Rc<
            RefCell<Option<penguinstone::services::x11_geometry::WindowGeometry>>,
        > = Rc::new(RefCell::new(None));

        // Opponent board popup and list window for hover-to-view boards
        let opponent_popup = Rc::new(OpponentBoardPopup::new(Arc::clone(&card_art)));
        let opponent_list = Rc::new(OpponentListWindow::new());

        // Wire up hover callback: when hovering over an opponent in the
        // list, show the popup with the last-seen board snapshot from the
        // log-derived board memory (stale fallback included — the popup
        // itself labels the staleness).
        {
            let popup_clone = Rc::clone(&opponent_popup);
            let boards_clone = Arc::clone(&opponent_boards);
            opponent_list.set_hover_callback(move |hover_info, x, y| match hover_info {
                Some(opp) => {
                    debug!(
                        "Opponent list hover: {} at ({}, {})",
                        opp.display_name, x, y
                    );
                    let snapshot = boards_clone.current_snapshot(opp.player_number);
                    // Ghost correction: when the opponent is dead the latest
                    // snapshot carries the Kel'Thuzad ghost hero; resolve the
                    // last non-ghost hero from the per-game history instead.
                    let hero = snapshot.as_ref().map(|s| {
                        let history = boards_clone.history(&s.game_id, opp.player_number);
                        resolve_hero_display(s, &history)
                    });
                    popup_clone.show(&opp.display_name, snapshot.as_ref(), hero.as_ref(), x, y);
                }
                None => {
                    popup_clone.hide();
                }
            });
        }

        // Hovering an opponent's portrait in the game shows their last board.
        // Mouse-slot fallback is ONLY used when game memory reading is unavailable,
        // and maps place 1..=8 against the full 8-player leaderboard (never the
        // 7-opponent list, which shifted every player below the local player by 1).
        {
            let popup = Rc::clone(&opponent_popup);
            let boards = Arc::clone(&opponent_boards);
            let list = Rc::clone(&opponent_list);
            glib::spawn_future_local(async move {
                while let Ok(slot) = portrait_hover_rx.recv().await {
                    let mem = penguinstone::services::hs_memory::view();
                    if mem.ok {
                        // Memory hover receiver below is authoritative and exact.
                        continue;
                    }
                    let Some(k) = slot else {
                        popup.hide();
                        continue;
                    };
                    let place = k as i32 + 1;
                    let live_places = penguinstone::services::minion_pool::live().places;
                    let player_id = live_places
                        .iter()
                        .find(|(_, p)| *p == place)
                        .map(|(id, _)| *id);
                    let Some(opp) = player_id.and_then(|id| list.opponent_by_player(id)) else {
                        popup.hide();
                        continue;
                    };
                    let snapshot = boards.current_snapshot(opp.player_number);
                    let hero = snapshot.as_ref().map(|s| {
                        let history = boards.history(&s.game_id, opp.player_number);
                        resolve_hero_display(s, &history)
                    });
                    popup.show(&opp.display_name, snapshot.as_ref(), hero.as_ref(), 0, 0);
                }
            });
        }

        // The game's memory says which exact portrait (by PLAYER_ID) is hovered:
        // show that opponent's last-seen board directly by player_id.
        {
            let popup = Rc::clone(&opponent_popup);
            let boards = Arc::clone(&opponent_boards);
            let list = Rc::clone(&opponent_list);
            let rx = penguinstone::services::hs_memory::hover_receiver();
            glib::spawn_future_local(async move {
                while let Ok(player) = rx.recv().await {
                    let Some(player_id) = player else {
                        popup.hide();
                        continue;
                    };
                    let opp = list.opponent_by_player(player_id);
                    let snapshot = boards.current_snapshot(player_id);
                    // Skip hovering our own portrait (neither in opponent list nor has an opponent board)
                    if opp.is_none() && snapshot.is_none() {
                        popup.hide();
                        continue;
                    }
                    let hero = snapshot.as_ref().map(|s| {
                        let history = boards.history(&s.game_id, player_id);
                        resolve_hero_display(s, &history)
                    });
                    let mem = penguinstone::services::hs_memory::view();
                    let name = mem
                        .names
                        .iter()
                        .find(|(id, _)| *id == player_id)
                        .map(|(_, n)| n.split('#').next().unwrap_or(n).to_string())
                        .or_else(|| opp.map(|o| o.display_name))
                        .unwrap_or_else(|| format!("Player {}", player_id));
                    popup.show(&name, snapshot.as_ref(), hero.as_ref(), 0, 0);
                }
            });
        }

        // Ratings next to the portraits (names from the game's memory).
        std::mem::forget(penguinstone::ui::panels::portrait_mmr::PortraitMmr::new());

        // Create the message handler with all dependencies
        let message_handler = Rc::new(UiMessageHandler::new(
            Rc::clone(&overlay_manager),
            Rc::clone(&hero_picking_window),
            Rc::clone(&composition_window),
            Rc::clone(&control_bar),
            Rc::clone(&opponent_list),
            Rc::clone(&opponent_popup),
            Rc::clone(&odds_window),
            Arc::clone(&activate_viewmodel),
            Arc::clone(&activate_hero_vm),
            Arc::clone(&activate_composition_vm),
            Arc::clone(&odds_viewmodel),
            Arc::clone(&opponent_boards),
            Rc::clone(&current_geometry),
            hs_running_initial,
        ));

        // Attach the Constructed (Standard/Wild/Arena) GTK4 overlay suite
        let constructed_overlay = ConstructedOverlaySuite::new(constructed_action_tx.clone());
        let preview_constructed = Rc::clone(&constructed_overlay);
        let preview_odds_vm = Arc::clone(&odds_viewmodel);
        let preview_odds_win = Rc::clone(&odds_window);
        message_handler.set_constructed_overlay(constructed_overlay);

        // Live Overlay Preview Mode handler (driven by `--preview` or Hub Preview buttons)
        glib::timeout_add_local(std::time::Duration::from_millis(220), move || {
            use penguinstone::ui::preview::{self, PreviewMode};
            if let Some(mode) = preview::take_pending() {
                match mode {
                    PreviewMode::Battlegrounds => {
                        let geom = preview::ensure_preview_geometry();
                        preview_constructed.hide();
                        preview::clear_arena_preview();
                        preview::populate_bg_preview();
                        if let Ok(mut vm) = preview_odds_vm.write() {
                            vm.set_overlay_visible(true);
                            vm.on_game_started();
                            vm.on_combat_started();
                            vm.set_result("Preview", 64.2, 12.1, 23.7, 5000);
                        }
                        preview_odds_win.update_geometry(geom.x, geom.y, geom.width, geom.height);
                        preview::set_active_mode(PreviewMode::Battlegrounds);
                        info!("Overlay Preview Mode enabled: Battlegrounds");
                    }
                    PreviewMode::Standard => {
                        let geom = preview::ensure_preview_geometry();
                        preview::clear_bg_preview();
                        preview::clear_arena_preview();
                        if let Ok(mut vm) = preview_odds_vm.write() {
                            vm.on_game_ended();
                        }
                        preview_constructed.update_geometry(Some(geom));
                        preview_constructed
                            .apply_snapshot(preview::build_standard_preview_snapshot());
                        preview::set_active_mode(PreviewMode::Standard);
                        info!("Overlay Preview Mode enabled: Standard");
                    }
                    PreviewMode::Arena => {
                        let _geom = preview::ensure_preview_geometry();
                        preview::clear_bg_preview();
                        if let Ok(mut vm) = preview_odds_vm.write() {
                            vm.on_game_ended();
                        }
                        preview_constructed.hide();
                        preview::populate_arena_preview();
                        preview::set_active_mode(PreviewMode::Arena);
                        info!("Overlay Preview Mode enabled: Arena");
                    }
                    PreviewMode::ArenaRedraftCut => {
                        let _geom = preview::ensure_preview_geometry();
                        preview::clear_bg_preview();
                        if let Ok(mut vm) = preview_odds_vm.write() {
                            vm.on_game_ended();
                        }
                        preview_constructed.hide();
                        preview::populate_arena_redraft_cut_preview();
                        preview::set_active_mode(PreviewMode::ArenaRedraftCut);
                        info!("Overlay Preview Mode enabled: Arena Redraft Cut");
                    }
                    PreviewMode::Off => {
                        preview::clear_bg_preview();
                        preview::clear_arena_preview();
                        if let Ok(mut vm) = preview_odds_vm.write() {
                            vm.on_game_ended();
                        }
                        preview_constructed.hide();
                        preview::set_active_mode(PreviewMode::Off);
                        preview::clear_preview_geometry_if_no_game();
                        info!("Overlay Preview Mode disabled");
                    }
                }
            }
            glib::ControlFlow::Continue
        });

        // Set up periodic polling for guide toggle state
        // This polls the control bar's active_guide() to switch between hero guide and composition guide
        {
            let control_bar_poll = Rc::clone(&control_bar);
            let hero_window_poll = Rc::clone(&hero_picking_window);
            let comp_window_poll = Rc::clone(&composition_window);
            let last_guide = Rc::new(std::cell::Cell::new(ActiveGuide::None));

            glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
                let current_guide = control_bar_poll.active_guide();

                // Only act on changes to avoid unnecessary show/hide calls
                if current_guide != last_guide.get() {
                    last_guide.set(current_guide);

                    match current_guide {
                        ActiveGuide::None => {
                            debug!("Hiding all guide panels");
                            hero_window_poll.hide();
                            comp_window_poll.hide();
                        }
                        ActiveGuide::HeroGuide => {
                            debug!("Switching to Hero Guide panel");
                            comp_window_poll.hide();
                            hero_window_poll.show();
                        }
                        ActiveGuide::CompositionGuide => {
                            debug!("Switching to Composition Guide panel");
                            hero_window_poll.hide();
                            comp_window_poll.show();
                        }
                    }
                }

                glib::ControlFlow::Continue
            });
        }

        // Set up periodic polling for opponents panel toggle state
        // This polls the control bar's opponents_panel_expanded() to control opponent list visibility
        {
            let control_bar_poll = Rc::clone(&control_bar);
            let opponent_list_poll = Rc::clone(&opponent_list);
            let last_expanded = Rc::new(std::cell::Cell::new(false));

            glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
                let current_expanded = control_bar_poll.opponents_panel_expanded();

                // Only act on changes to avoid unnecessary calls
                if current_expanded != last_expanded.get() {
                    last_expanded.set(current_expanded);
                    opponent_list_poll.set_expanded(current_expanded);
                }

                glib::ControlFlow::Continue
            });
        }

        // The Battlegrounds menu on screen means no game is running: close
        // out a game whose end the log didn't show.
        {
            let handler = Rc::clone(&message_handler);
            let seen = std::cell::Cell::new(
                penguinstone::services::mmr::MENU_SEEN_GENERATION
                    .load(std::sync::atomic::Ordering::Relaxed),
            );
            glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
                let now = penguinstone::services::mmr::MENU_SEEN_GENERATION
                    .load(std::sync::atomic::Ordering::Relaxed);
                if now != seen.get() {
                    seen.set(now);
                    handler.on_menu_seen();
                }
                glib::ControlFlow::Continue
            });
        }

        // Set up message receiver in the glib main context
        let rx_clone = rx.clone();
        glib::spawn_future_local(async move {
            while let Ok(message) = rx_clone.recv().await {
                message_handler.handle(message);
            }
            debug!("UI message channel closed");
        });
    });

    app.connect_shutdown(|_app| {
        info!("GTK4 application shutdown");
    });

    // Run the GTK4 main loop
    let code = app.run();
    // Exit right away: waiting for background threads to wind down could
    // leave a copy running without a window.
    std::process::exit(if code == glib::ExitCode::SUCCESS { 0 } else { 1 });
}

/// Load CSS stylesheet for panel styling.
/// Holds `~/bglnx-tracker/tracker.lock` while this copy runs; None when
/// another copy still holds it after a few seconds.
fn single_instance_lock() -> Option<File> {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    let dir = PathBuf::from(home).join("bglnx-tracker");
    let _ = std::fs::create_dir_all(&dir);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("tracker.lock"))
        .ok()?;
    for _ in 0..40 {
        match file.try_lock() {
            Ok(()) => return Some(file),
            Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(std::time::Duration::from_millis(250)),
            // Locking unsupported here: don't block the tracker over it.
            Err(_) => return Some(file),
        }
    }
    None
}

fn load_panel_css() {
    use penguinstone::ui::panels::opponent_board_popup::OpponentBoardPopup;
    use penguinstone::ui::panels::opponent_list::opponent_list_css;

    let css = gtk4::CssProvider::new();

    // Combine panel CSS with popup CSS and opponent list CSS
    let panel_css = r"
        .panel {
            background-color: rgba(0, 0, 0, 0.7);
            border-radius: 8px;
            padding: 8px 12px;
        }

        .turn-counter-panel {
            background-color: rgba(30, 30, 30, 0.85);
            border: 1px solid rgba(255, 255, 255, 0.2);
        }

        .turn-counter-label {
            color: #ffffff;
            font-size: 18px;
            font-weight: bold;
            font-family: monospace;
        }
        ";

    let popup_css = OpponentBoardPopup::apply_css();
    let opponent_css = opponent_list_css();
    let combined_css = format!("{}\n{}\n{}", panel_css, popup_css, opponent_css);

    css.load_from_string(&combined_css);

    gtk4::style_context_add_provider_for_display(
        &gtk4::gdk::Display::default().expect("Could not get default display"),
        &css,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

/// Fetch live Battlegrounds hero tier & winrate statistics (All + High MMR)
/// from Firestone's current-patch feed, falling back to HSReplay public guides
/// if stats are unavailable.
async fn fetch_hero_stats(
    choices: Vec<HeroChoice>,
    tx: async_channel::Sender<UiCommand>,
    card_db: Arc<CardDatabase>,
    client: Arc<HSReplayClient>,
) {
    use penguinstone::services::bg_hero_stats::{BgHeroStatsService, HeroMultiMmrStats};

    // 1. Live multi-MMR hero tier & winrate stats (prefetched at startup -> instant).
    let stats_svc = BgHeroStatsService::global();
    stats_svc.ensure_loaded(false).await;
    let multi_stats: Vec<(String, HeroMultiMmrStats)> = choices
        .iter()
        .filter_map(|c| stats_svc.lookup(&c.card_id).map(|m| (c.card_id.clone(), m)))
        .collect();

    if !multi_stats.is_empty() {
        info!(
            "Sending multi-MMR hero tier stats for {}/{} offered heroes",
            multi_stats.len(),
            choices.len()
        );
        let _ = tx
            .send(UiCommand::HeroPicking(
                HeroPickingCommand::MultiStatsLoaded { stats: multi_stats },
            ))
            .await;
    }

    // 2. Also resolve DBF IDs & fetch HSReplay public text guides (used as fallback
    //    if offline or for post-pick hero guides).
    let card_id_to_dbf_id: Vec<(String, i32)> = choices
        .iter()
        .filter_map(|c| {
            card_db
                .get_base_hero_dbf_id(&c.card_id)
                .map(|dbf_id| (c.card_id.clone(), dbf_id))
        })
        .collect();

    if card_id_to_dbf_id.is_empty() {
        return;
    }

    let _ = tx
        .send(UiCommand::HeroPicking(HeroPickingCommand::DbfIdsResolved {
            card_id_to_dbf_id: card_id_to_dbf_id.clone(),
        }))
        .await;

    let dbf_ids: Vec<i32> = card_id_to_dbf_id
        .iter()
        .map(|(_, dbf_id)| *dbf_id)
        .collect();

    if let Ok(hero_infos) = client.get_hero_info(&dbf_ids, penguinstone::i18n::lang().card_locale()).await {
        let guides: Vec<(i32, String)> = hero_infos
            .iter()
            .filter_map(|info| info.guide.as_ref().map(|g| (info.dbf_id, g.clone())))
            .collect();
        if !guides.is_empty() {
            let _ = tx
                .send(UiCommand::HeroPicking(HeroPickingCommand::GuidesLoaded {
                    guides,
                }))
                .await;
        }
    }
}

/// Sync any newly written bytes from `Decks.log` (including across Hearthstone
/// session rotations) into `ConstructedTracker`.
fn sync_decks_log(
    tracker: &mut penguinstone::constructed::ConstructedTracker,
    power_log_hint: &std::path::Path,
    decks_path: &mut Option<PathBuf>,
    decks_offset: &mut u64,
) -> bool {
    use std::io::{Read, Seek, SeekFrom};

    // Re-check for a newer Hearthstone_* session folder's Decks.log
    // Works both when power_log_hint is .../Logs/Hearthstone_*/Power.log and
    // on first launch when it is .../Logs/Power.log.
    let logs_dir = power_log_hint.parent().and_then(|p| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with("Hearthstone_") {
            p.parent().map(std::path::Path::to_path_buf)
        } else if name.eq_ignore_ascii_case("Logs") {
            Some(p.to_path_buf())
        } else {
            None
        }
    });
    if let Some(logs_dir) = logs_dir {
        if let Ok(entries) = std::fs::read_dir(logs_dir) {
            let newest = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_dir()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.starts_with("Hearthstone_"))
                })
                .max();
            if let Some(session_dir) = newest {
                let candidate = session_dir.join("Decks.log");
                if candidate.is_file() && decks_path.as_ref() != Some(&candidate) {
                    *decks_path = Some(candidate);
                    *decks_offset = 0;
                }
            }
        }
    }

    let Some(ref path) = *decks_path else {
        return false;
    };
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(meta) = file.metadata() else {
        return false;
    };
    let len = meta.len();
    if len < *decks_offset {
        *decks_offset = 0;
    }
    if len == *decks_offset {
        return false;
    }
    if file.seek(SeekFrom::Start(*decks_offset)).is_err() {
        return false;
    }
    let mut buf = Vec::new();
    if file.read_to_end(&mut buf).is_err() {
        return false;
    }
    *decks_offset = len;
    let text = String::from_utf8_lossy(&buf);
    let mut any = false;
    for line in text.lines() {
        if tracker.feed_decks_line(line) {
            any = true;
        }
    }
    any
}

type HsMonkFetchMsg = (
    String,
    bool,
    Result<Vec<penguinstone::constructed::hsmonk::ArchetypeMatch>, String>,
);

fn spawn_hsmonk_fetch(
    constructed: &mut penguinstone::constructed::ConstructedTracker,
    card_db: &CardDatabase,
    hsmonk_res_tx: &tokio::sync::mpsc::UnboundedSender<HsMonkFetchMsg>,
    force: bool,
) {
    let Some((deckstring, card_ids, class_key, is_wild)) =
        constructed.pending_hsmonk_fetch(card_db, force)
    else {
        return;
    };
    constructed.set_hsmonk_fetching(deckstring.clone(), is_wild);
    let tx = hsmonk_res_tx.clone();
    tokio::spawn(async move {
        let res = penguinstone::constructed::hsmonk::fetch_for_deck(
            deckstring.clone(),
            card_ids,
            class_key,
            is_wild,
            force,
        )
        .await;
        let _ = tx.send((deckstring, is_wild, res));
    });
}

fn spawn_hsmonk_prewarm_for_deck_id(
    constructed: &mut penguinstone::constructed::ConstructedTracker,
    deck_id: i64,
    card_db: &CardDatabase,
    hsmonk_res_tx: &tokio::sync::mpsc::UnboundedSender<HsMonkFetchMsg>,
) {
    let Some((deckstring, card_ids, class_key, is_wild)) =
        constructed.pending_hsmonk_fetch_for_deck_id(deck_id, card_db)
    else {
        return;
    };
    constructed.set_hsmonk_fetching(deckstring.clone(), is_wild);
    let tx = hsmonk_res_tx.clone();
    tokio::spawn(async move {
        let res = penguinstone::constructed::hsmonk::fetch_for_deck(
            deckstring.clone(),
            card_ids,
            class_key,
            is_wild,
            false,
        )
        .await;
        let _ = tx.send((deckstring, is_wild, res));
    });
}

fn handle_constructed_action(
    constructed: &mut penguinstone::constructed::ConstructedTracker,
    action: ConstructedUiAction,
    card_db: &CardDatabase,
    hsguru_res_tx: &tokio::sync::mpsc::UnboundedSender<
        Result<penguinstone::constructed::hsguru::ResolvedHsGuruDeck, String>,
    >,
    hsmonk_res_tx: &tokio::sync::mpsc::UnboundedSender<HsMonkFetchMsg>,
) {
    match action {
        ConstructedUiAction::ToggleSecret(cid) => {
            constructed.toggle_secret_ruled_out(&cid);
        }
        ConstructedUiAction::ImportDeck(text) => {
            if let Some(deck) = constructed.set_manual_deck_from_text(&text) {
                info!("Imported Constructed deck manually: {}", deck.name);
                spawn_hsmonk_fetch(constructed, card_db, hsmonk_res_tx, false);
            }
        }
        ConstructedUiAction::ImportArchetype(text) => {
            if let Some(name) = constructed.add_reference_archetype_from_text(&text, card_db) {
                info!("Added opponent reference archetype: {name}");
            }
        }
        ConstructedUiAction::CompareHsGuru(text) => {
            if let Some(resolved) = penguinstone::constructed::hsguru::extract_deck_offline(&text) {
                apply_hsguru_result(constructed, Ok(resolved), card_db);
            } else {
                constructed.set_hsguru_status(Some("Fetching HSGuru deck...".to_string()));
                let res_tx = hsguru_res_tx.clone();
                tokio::spawn(async move {
                    let res =
                        penguinstone::constructed::hsguru::resolve_hsguru_input(&text).await;
                    let _ = res_tx.send(res);
                });
            }
        }
        ConstructedUiAction::ClearHsGuruDiff => {
            constructed.clear_hsguru_diff();
        }
        ConstructedUiAction::ToggleMulliganMatchupMode => {
            constructed.toggle_mulligan_matchup_mode();
        }
        ConstructedUiAction::CycleMulliganArchetype(delta) => {
            constructed.cycle_mulligan_archetype(delta);
        }
        ConstructedUiAction::RefreshMulliganStats => {
            spawn_hsmonk_fetch(constructed, card_db, hsmonk_res_tx, true);
        }
    }
}

fn apply_hsguru_result(
    constructed: &mut penguinstone::constructed::ConstructedTracker,
    res: Result<penguinstone::constructed::hsguru::ResolvedHsGuruDeck, String>,
    card_db: &CardDatabase,
) {
    match res {
        Ok(resolved) => {
            info!("Comparing active deck against HSGuru list: {}", resolved.name);
            if let Err(err) = constructed.apply_hsguru_reference(resolved, card_db) {
                constructed.set_hsguru_status(Some(err));
            }
        }
        Err(err) => {
            constructed.set_hsguru_status(Some(err));
        }
    }
}

/// Run the log watcher on the tokio runtime.
async fn run_log_watcher(
    log_path: PathBuf,
    tx: async_channel::Sender<UiMessage>,
    hs_running: Arc<std::sync::atomic::AtomicBool>,
    opponent_boards: Arc<OpponentBoards>,
    mut constructed_action_rx: tokio::sync::mpsc::UnboundedReceiver<ConstructedUiAction>,
) -> Result<()> {
    info!("Starting log watcher for: {:?}", log_path);

    // Create components
    let watcher = LogWatcher::new(&log_path);
    let mut parser = LogParser::new();

    // Use GameController instead of raw GameState
    // Start in catchup mode - switched to real-time when CATCHUP_COMPLETE_MARKER received
    let mut controller = GameController::new(true);

    // Constructed (Standard / Wild / Arena) tracker running alongside BG controller
    let mut constructed = penguinstone::constructed::ConstructedTracker::new();
    constructed.open_default_history();
    let (hsguru_res_tx, mut hsguru_res_rx) = tokio::sync::mpsc::unbounded_channel::<
        Result<penguinstone::constructed::hsguru::ResolvedHsGuruDeck, String>,
    >();
    let (hsmonk_res_tx, mut hsmonk_res_rx) = tokio::sync::mpsc::unbounded_channel::<HsMonkFetchMsg>();
    let mut decks_log_path = LogWatcher::decks_log_path_for(&log_path);
    let mut decks_log_offset: u64 = 0;
    let mut constructed_dirty = false;
    let mut last_constructed_emit = Instant::now();
    let mut last_preview_deck_id: Option<i64> = None;
    let mut deck_preview_tick = tokio::time::interval(Duration::from_millis(350));
    deck_preview_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    // Initialize card database for CardID -> DBF ID lookups
    let mut card_db = CardDatabase::new();
    match card_db.load().await {
        Ok(()) => info!(
            "Card database loaded: {} cards ({} BG heroes)",
            card_db.len(),
            card_db.bg_heroes().count()
        ),
        Err(e) => warn!(
            "Failed to load card database: {} - hero stats will not work",
            e
        ),
    }
    // Always check HearthstoneJSON ETag on startup (fast 4s HEAD); if a new
    // Hearthstone patch landed, re-download cards.json & clear stale card renders
    // automatically so BG pools and card text stay up to date with zero user action.
    let cards_patched = match card_db
        .refresh_if_stale(penguinstone::constructed::edge_cases::HARDCODED_CARDS)
        .await
    {
        Ok((updated, _alerts)) => updated,
        Err(e) => {
            debug!("Card database ETag check skipped/failed (offline?): {e}");
            false
        }
    };
    card_db.localize(cards_patched).await;
    penguinstone::services::minion_pool::init(&card_db);
    penguinstone::services::hs_memory::start();
    // Silently keep the BG combat simulator, its card DB, and live BG hero & Timewarped stats current in the background.
    tokio::spawn(async move {
        tokio::join!(
            penguinstone::services::bg_hero_stats::BgHeroStatsService::global()
                .ensure_loaded(cards_patched),
            penguinstone::services::bg_timewarped_stats::BgTimewarpedStatsService::global()
                .ensure_loaded(cards_patched),
            async {
                SimulatorService::ensure_node_available().await;
                SimulatorService::ensure_firestone_cards(cards_patched).await;
                SimulatorService::auto_update_if_writable(cards_patched).await;
            }
        );
    });
    let card_db = Arc::new(card_db);

    // Preload Decks.log so queued Constructed decklists are ready immediately
    sync_decks_log(&mut constructed, &log_path, &mut decks_log_path, &mut decks_log_offset);

    // Initialize HSReplay API client
    let hsreplay_client = Arc::new(HSReplayClient::new());

    // Start watching
    let mut rx = watcher.watch().await?;

    // Persistent simulator sidecar (lazy-spawned on first combat).
    use std::sync::Arc;
    let simulator: Arc<tokio::sync::Mutex<SimulatorService>> =
        Arc::new(tokio::sync::Mutex::new(SimulatorService::default()));

    // Combat-odds dispatch wiring (sidecar + snapshot-retry state). The
    // board memory was created on the main thread and cloned in here (the
    // log loop writes snapshots; the UI popup reads them).
    let config = Config::load();
    let mut sim_wiring = CombatSimWiring {
        simulator,
        pending: None,
        game_id: None,
        boards: opponent_boards,
        reruns_enabled: config.mid_combat_reruns,
        latest_odds_generation: Arc::new(AtomicU64::new(0)),
    };
    controller.set_mid_combat_reruns(config.mid_combat_reruns);

    info!("PenguinStone ready — waiting for Hearthstone (overlays appear automatically in-game). Press Ctrl+C to exit.");

    let mut lines_received = 0u64;
    let mut events_parsed = 0u64;
    let mut last_report = std::time::Instant::now();

    // Track game_id from CREATE_GAME log line (keys the opaque SQLite history)
    let mut pending_game_id: Option<String> = None;

    // Deferred catch-up snapshot captures: opponent-side state (PLAYER_ID,
    // hero, minions) often arrives a few log lines after the replayed phase
    // flip. Pending captures must survive ACROSS log events, so this list
    // lives in the log-processing loop scope — a per-event local would be
    // dropped after every event and the capture would never be fulfilled
    // (Fix 2).
    let mut deferred_catchup_captures: Vec<(i32, u32)> = Vec::new();

    loop {
        // Drain any completed async HSGuru lookups
        while let Ok(res) = hsguru_res_rx.try_recv() {
            apply_hsguru_result(&mut constructed, res, &card_db);
            let snap = constructed.snapshot(&card_db);
            let _ = tx.send_blocking(UiCommand::Constructed(ConstructedCommand::Snapshot(
                Box::new(snap),
            )));
            constructed_dirty = false;
            last_constructed_emit = Instant::now();
        }

        // Drain any completed async HSMonk mulligan lookups
        while let Ok((code, is_wild, res)) = hsmonk_res_rx.try_recv() {
            if let Ok(ref matches) = res
                && let Some(top) = matches.first()
            {
                info!(
                    "HSMonk mulligan match: {} ({:.0}%, {}/{} cards)",
                    top.archetype.display_name,
                    top.score * 100.0,
                    top.matched_cards,
                    top.total_cards
                );
            }
            constructed.apply_hsmonk_result(code, is_wild, res);
            if constructed.current_mode().is_constructed() {
                let snap = constructed.snapshot(&card_db);
                let _ = tx.send_blocking(UiCommand::Constructed(ConstructedCommand::Snapshot(
                    Box::new(snap),
                )));
                constructed_dirty = false;
                last_constructed_emit = Instant::now();
            }
        }

        // Drain any interactive Constructed UI actions (secret toggle, HSGuru diff, mulligan controls)
        while let Ok(action) = constructed_action_rx.try_recv() {
            handle_constructed_action(
                &mut constructed,
                action,
                &card_db,
                &hsguru_res_tx,
                &hsmonk_res_tx,
            );
            let snap = constructed.snapshot(&card_db);
            let _ = tx.send_blocking(UiCommand::Constructed(ConstructedCommand::Snapshot(
                Box::new(snap),
            )));
            constructed_dirty = false;
            last_constructed_emit = Instant::now();
        }

        // While a combat simulation is pending, interleave log reading with
        // the retry schedule: wait until the next retry deadline OR the next
        // log line, whichever comes first. Log processing continues between
        // retries, so each attempt sees the freshest game state without any
        // shared lock.
        let line = if let Some(pending) = sim_wiring.pending.as_ref() {
            let timeout = pending
                .next_retry_at
                .saturating_duration_since(Instant::now());
            if timeout.is_zero() {
                // Gate (Fix 5): never dispatch a simulation without
                // Hearthstone running (e.g. the game closed mid-retry
                // schedule, or a stale Power.log replay). Drop the pending
                // entry — combat is over from the tracker's perspective.
                if !hs_running.load(std::sync::atomic::Ordering::SeqCst) {
                    info!(
                        "Dropping pending combat simulation (turn {}) — Hearthstone not running",
                        pending.turn
                    );
                    sim_wiring.pending = None;
                    continue;
                }
                service_pending_combat_sim(&mut sim_wiring, controller.state(), &tx);
                continue;
            }
            match tokio::time::timeout(timeout, rx.recv()).await {
                Ok(line) => line,
                Err(_elapsed) => continue, // retry deadline reached
            }
        } else if constructed_dirty {
            // Flush debounced Constructed snapshot once the log burst settles
            match tokio::time::timeout(Duration::from_millis(120), rx.recv()).await {
                Ok(line) => line,
                Err(_elapsed) => {
                    let snap = constructed.snapshot(&card_db);
                    let _ = tx.send_blocking(UiCommand::Constructed(ConstructedCommand::Snapshot(
                        Box::new(snap),
                    )));
                    constructed_dirty = false;
                    last_constructed_emit = Instant::now();
                    continue;
                }
            }
        } else if penguinstone::services::minion_pool::needs_rescan() {
            // Catch up the minion list (shop, tribes) once the log goes quiet.
            match tokio::time::timeout(Duration::from_millis(450), rx.recv()).await {
                Ok(line) => line,
                Err(_elapsed) => {
                    penguinstone::services::minion_pool::observe_state_now(controller.state());
                    continue;
                }
            }
        } else {
            // Poll constructed_action_rx, hsguru_res_rx, and Play-screen deck picker alongside rx.recv()
            tokio::select! {
                line = rx.recv() => line,
                _ = deck_preview_tick.tick() => {
                    let mem = penguinstone::services::hs_memory::view();
                    let mem_in_menu = mem.ok
                        && mem
                            .scene
                            .is_some_and(|s| s != penguinstone::services::hs_memory::SCENE_GAMEPLAY);
                    let in_constructed_match = !mem_in_menu
                        && constructed.current_mode().is_constructed()
                        && constructed.current_game().is_some_and(|g| !g.complete);
                    let in_bg_match = !mem_in_menu && controller.state().phase().is_in_game();
                    if !controller.is_catchup() && !in_constructed_match && !in_bg_match {
                        let sel = if penguinstone::ui::user_layout::std_deck_preview_visible() {
                            mem.selected_deck_id
                        } else {
                            None
                        };
                        if sel != last_preview_deck_id {
                            last_preview_deck_id = sel;
                            match sel {
                                Some(deck_id) => {
                                    sync_decks_log(
                                        &mut constructed,
                                        &log_path,
                                        &mut decks_log_path,
                                        &mut decks_log_offset,
                                    );
                                    if let Some(snap) = constructed.preview_deck_snapshot(deck_id, &card_db) {
                                        info!(
                                            "Play-screen deck preview: '{}' (id={}, {} cards)",
                                            snap.view.deck_name, deck_id, snap.view.remaining_total
                                        );
                                        if penguinstone::ui::user_layout::std_mulligan_visible() {
                                            spawn_hsmonk_prewarm_for_deck_id(
                                                &mut constructed,
                                                deck_id,
                                                &card_db,
                                                &hsmonk_res_tx,
                                            );
                                        }
                                        let _ = tx.send_blocking(UiCommand::Constructed(
                                            ConstructedCommand::Snapshot(Box::new(snap)),
                                        ));
                                    } else {
                                        warn!(
                                            "Play-screen deck preview: deck_id {} not found in Decks.log library",
                                            deck_id
                                        );
                                        let _ = tx.send_blocking(UiCommand::Constructed(
                                            ConstructedCommand::Clear,
                                        ));
                                    }
                                }
                                None => {
                                    let _ = tx.send_blocking(UiCommand::Constructed(
                                        ConstructedCommand::Clear,
                                    ));
                                }
                            }
                        }
                    } else if last_preview_deck_id.is_some() {
                        last_preview_deck_id = None;
                    }
                    continue;
                }
                Some(res) = hsguru_res_rx.recv() => {
                    apply_hsguru_result(&mut constructed, res, &card_db);
                    let snap = constructed.snapshot(&card_db);
                    let _ = tx.send_blocking(UiCommand::Constructed(ConstructedCommand::Snapshot(
                        Box::new(snap),
                    )));
                    constructed_dirty = false;
                    last_constructed_emit = Instant::now();
                    continue;
                }
                Some((code, is_wild, res)) = hsmonk_res_rx.recv() => {
                    if let Ok(ref matches) = res
                        && let Some(top) = matches.first()
                    {
                        info!(
                            "HSMonk mulligan match: {} ({:.0}%, {}/{} cards)",
                            top.archetype.display_name,
                            top.score * 100.0,
                            top.matched_cards,
                            top.total_cards
                        );
                    }
                    constructed.apply_hsmonk_result(code, is_wild, res);
                    if constructed.current_mode().is_constructed() {
                        let snap = constructed.snapshot(&card_db);
                        let _ = tx.send_blocking(UiCommand::Constructed(ConstructedCommand::Snapshot(
                            Box::new(snap),
                        )));
                        constructed_dirty = false;
                        last_constructed_emit = Instant::now();
                    }
                    continue;
                }
                Some(action) = constructed_action_rx.recv() => {
                    handle_constructed_action(
                        &mut constructed,
                        action,
                        &card_db,
                        &hsguru_res_tx,
                        &hsmonk_res_tx,
                    );
                    let snap = constructed.snapshot(&card_db);
                    let _ = tx.send_blocking(UiCommand::Constructed(ConstructedCommand::Snapshot(
                        Box::new(snap),
                    )));
                    constructed_dirty = false;
                    last_constructed_emit = Instant::now();
                    continue;
                }
            }
        };
        let Some(line) = line else { break };
        // Check for catchup complete marker
        if line == LogWatcher::CATCHUP_COMPLETE_MARKER {
            info!(
                "Catchup complete - current state: turn={}, is_bg={}, phase={:?}",
                controller.state().bg_turn(),
                controller.state().is_battlegrounds(),
                controller.state().phase()
            );
            controller.set_catchup(false); // Switch to real-time mode
            // Fix (Bug 1): catch-up skips the real-time `GameStarted` path
            // that normally attaches the parsed game_id to the sim wiring —
            // on a mid-game restart nothing else consumes pending_game_id,
            // so attach it to the wiring here, before any live combat can
            // dispatch and warn "No game_id at combat start".
            // Take pending_game_id - it was captured during catchup when CREATE_GAME was parsed
            let game_id = pending_game_id.take();
            if let Some(ref game_id) = game_id
                && sim_wiring.game_id.as_deref() != Some(game_id.as_str())
            {
                sim_wiring.game_id = Some(game_id.clone());
                // New game (mid-game restart into a fresh game): invalidate
                // the boards from any previous session, like GameStarted does.
                sim_wiring.boards.new_game();
            }
            info!("CatchupComplete with game_id: {:?}", sim_wiring.game_id);

            // Final capture pass before the deferred list goes away: the
            // post-catchup state has every player's number and hero
            // resolved, so every still-pending snapshot must be fulfillable
            // HERE — dropping the list would silently lose the "last seen"
            // boards the opponent popup needs (Fix 2).
            let captured = fulfill_pending_catchup_captures(
                controller.state(),
                &sim_wiring,
                &deferred_catchup_captures,
            );
            deferred_catchup_captures.clear();
            if captured > 0 {
                info!("CatchupComplete: fulfilled {captured} deferred opponent snapshots");
            }

            let turn = u32::try_from(controller.state().bg_turn()).unwrap_or(0);
            let is_active =
                controller.state().is_battlegrounds() && controller.state().phase().is_in_game();
            if is_active {
                penguinstone::services::session::observe_state(controller.state());
                penguinstone::services::session::observe_battle_tag(controller.local_battle_tag());
                penguinstone::services::minion_pool::observe_state_now(controller.state());
            } else {
                penguinstone::services::minion_pool::game_ended();
                penguinstone::services::session::clear_counters();
            }
            let _ = tx.send_blocking(UiCommand::Game(GameCommand::CatchupComplete {
                turn,
                is_game_active: is_active,
                game_id,
            }));

            // Sync Decks.log, persist any completed match, and emit Constructed snapshot if active
            sync_decks_log(&mut constructed, &log_path, &mut decks_log_path, &mut decks_log_offset);
            constructed.record_completed_game_if_ready(&card_db);
            if penguinstone::ui::user_layout::std_mulligan_visible() {
                spawn_hsmonk_fetch(&mut constructed, &card_db, &hsmonk_res_tx, false);
            }
            let c_snap = constructed.snapshot(&card_db);
            if c_snap.active {
                info!(
                    "CatchupComplete: active Constructed game detected ({:?})",
                    c_snap.mode
                );
                let _ = tx.send_blocking(UiCommand::Constructed(ConstructedCommand::Snapshot(
                    Box::new(c_snap),
                )));
            }

            // If game is active, also send opponent list so it displays immediately after catchup
            if is_active {
                let player_numbers = controller.state().opponent_player_numbers_by_leaderboard();
                let player_names = controller.state().opponent_names();
                if !player_numbers.is_empty() {
                    info!(
                        "Sending OpponentListUpdated after catchup: {} opponents",
                        player_numbers.len()
                    );
                    let _ = tx.send_blocking(UiCommand::Opponent(OpponentCommand::ListUpdated {
                        player_numbers,
                        player_names,
                    }));
                }
            }
            continue;
        }

        lines_received += 1;

        // Debug: Log every 100th line to see what we're receiving
        if lines_received <= 5 || lines_received.is_multiple_of(100) {
            debug!("Line {}: {}", lines_received, &line[..line.len().min(120)]);
        }

        // Check for CREATE_GAME in raw log line to extract stable game_id
        // This happens before parsing so we have access to the raw timestamp
        if line.contains("CREATE_GAME") {
            // Re-sync Decks.log right at game start to capture "Finding Game With Deck:"
            sync_decks_log(&mut constructed, &log_path, &mut decks_log_path, &mut decks_log_offset);
            let date = get_current_date();
            if let Some(game_id) = parse_game_id_from_log_timestamp(&line, &date) {
                info!("Parsed game_id from CREATE_GAME line: {}", game_id);
                // Fix (Bug 1): attach the game_id to the sim wiring as soon
                // as it is parsed, not only on the real-time GameStarted path
                // — a mid-game catch-up has no real-time GameStarted, and
                // catch-up combat snapshots need a game_id to be recordable.
                if sim_wiring.game_id.as_deref() != Some(game_id.as_str()) {
                    sim_wiring.game_id = Some(game_id.clone());
                    sim_wiring.boards.new_game();
                }
                pending_game_id = Some(game_id);
            } else {
                warn!("Failed to parse game_id from CREATE_GAME line, will use fallback");
            }
        }

        // Feed raw line to Constructed tracker alongside Battlegrounds controller
        let was_constructed = constructed.current_mode().is_constructed();
        if constructed.feed_power_line(&line) && !controller.is_catchup() {
            let now_constructed = constructed.current_mode().is_constructed();
            let mode_just_entered = !was_constructed && now_constructed;
            if mode_just_entered {
                info!(
                    "Constructed match detected ({:?}) — switching to Constructed overlay group",
                    constructed.current_mode()
                );
                // Ensure no Battlegrounds live state lingers from pre-GameType CREATE_GAME lines
                penguinstone::services::minion_pool::game_ended();
                penguinstone::services::bg_timewarped_shop::reset();
                if penguinstone::ui::user_layout::std_mulligan_visible() {
                    spawn_hsmonk_fetch(&mut constructed, &card_db, &hsmonk_res_tx, false);
                }
            }
            if mode_just_entered
                || last_constructed_emit.elapsed() >= Duration::from_millis(120)
                || line.contains("STATE value=COMPLETE")
                || line.contains("MULLIGAN_STATE")
                || line.contains("SendChoices")
                || line.contains("ChoiceType=MULLIGAN")
            {
                if line.contains("STATE value=COMPLETE")
                    || constructed.current_game().is_some_and(|g| g.complete)
                {
                    constructed.record_completed_game_if_ready(&card_db);
                }
                let snap = constructed.snapshot(&card_db);
                let _ = tx.send_blocking(UiCommand::Constructed(ConstructedCommand::Snapshot(
                    Box::new(snap),
                )));
                constructed_dirty = false;
                last_constructed_emit = Instant::now();
            } else {
                constructed_dirty = true;
            }
        }

        if !constructed.current_mode().is_constructed() {
            penguinstone::services::bg_timewarped_shop::feed_power_line(&line);
        }

        if !constructed.current_mode().is_constructed()
            && let Some(event) = parser.parse_line(&line)
        {
            events_parsed += 1;

            // Process event through controller and dispatch state changes
            process_and_dispatch(
                &mut controller,
                event,
                &tx,
                Arc::clone(&card_db),
                Arc::clone(&hsreplay_client),
                &mut pending_game_id,
                &mut sim_wiring,
                &mut deferred_catchup_captures,
            );
        }

        // Periodic stats report
        if last_report.elapsed().as_secs() >= 10 {
            debug!(
                "Stats: {} lines received, {} events parsed",
                lines_received, events_parsed
            );
            last_report = std::time::Instant::now();
        }
    }

    Ok(())
}

/// Process a log event through the GameController and dispatch resulting state changes to UI.
///
/// This function acts as an adapter between the GameController (which emits UI-neutral
/// StateChange events) and the UI layer (which expects UiMessage sends).
///
/// Special handling:
/// - `HeroChoicesAvailable`: Spawns async API fetch for hero stats
/// - `LocalPlayerIdentified`: Sets up HSReplay client with account IDs
/// - `CombatStarted`: Records the opponent board snapshot + dispatches combat odds
/// - `GameStarted`: Uses pending_game_id if available (from CREATE_GAME timestamp)
#[allow(clippy::too_many_arguments)]
fn process_and_dispatch(
    controller: &mut GameController,
    event: LogEvent,
    ui_tx: &async_channel::Sender<UiMessage>,
    card_db: Arc<CardDatabase>,
    hsreplay_client: Arc<HSReplayClient>,
    pending_game_id: &mut Option<String>,
    sim_wiring: &mut CombatSimWiring,
    deferred_catchup_captures: &mut Vec<(i32, u32)>,
) {
    use penguinstone::services::log_parser::PlayerEvent;

    // Capture original event data we need before controller consumes it
    let hero_choices = match &event {
        LogEvent::Player(PlayerEvent::HeroChoicesAvailable { choices }) => Some(choices.clone()),
        _ => None,
    };

    // Create hero name resolver closure from CardDatabase
    let card_db_ref = Arc::clone(&card_db);
    let hero_name_resolver =
        move |card_id: &str| -> Option<String> { card_db_ref.hero_name(card_id).map(String::from) };

    // Deferred catch-up snapshot captures live in the log-processing loop
    // scope so they survive across events (see run_log_loop). The retry on
    // every subsequent catch-up event happens in the tail block below.

    // Process event through controller
    let state_changes = controller.process_event(event, Some(&hero_name_resolver));
    // Counters panel + minion pool: skip during catchup replay so old/historical
    // games never flash BG overlays or stall startup.
    if !controller.is_catchup() {
        penguinstone::services::session::observe_state(controller.state());
        penguinstone::services::session::observe_battle_tag(controller.local_battle_tag());
        penguinstone::services::minion_pool::observe_state(controller.state());
    }

    // Dispatch each state change to the UI
    for change in state_changes {
        match change {
            StateChange::GameStarted => {
                // Use the pending game_id from CREATE_GAME log line, or a
                // fallback — but never clobber a game_id the catch-up path
                // already attached to the wiring (mid-game restart with no
                // fresh CREATE_GAME in the real-time stream).
                let (game_id, fresh) = match pending_game_id.take() {
                    Some(gid) => (gid, true),
                    None => match sim_wiring.game_id.clone() {
                        Some(gid) => (gid, false),
                        None => {
                            warn!("No pending game_id from log timestamp, using fallback");
                            (generate_game_id(), true)
                        }
                    },
                };
                if fresh {
                    penguinstone::services::minion_pool::new_game();
                    // A new game invalidates any simulation pending from the previous one.
                    sim_wiring.pending = None;
                    sim_wiring.game_id = Some(game_id.clone());
                    sim_wiring.boards.new_game();
                    // Pre-warm the Node combat simulator sidecar during hero selection so
                    // Turn 1 combat odds compute immediately without a ~4s cold start.
                    let sim_warm = Arc::clone(&sim_wiring.simulator);
                    tokio::spawn(async move {
                        let mut sim = sim_warm.lock().await;
                        if let Err(e) = sim.ensure_running().await {
                            debug!("Simulator sidecar pre-warm skipped: {e}");
                        }
                    });
                }
                let _ = ui_tx.send_blocking(UiCommand::Game(GameCommand::Started { game_id }));
            }

            StateChange::GameEnded {
                placement,
                hero_card_id,
                duration_secs,
            } => {
                info!(
                    "Game ended - placement: {:?}, hero: {:?}, duration: {:?}s",
                    placement, hero_card_id, duration_secs
                );

                let hero_name = hero_card_id
                    .as_deref()
                    .and_then(|cid| card_db.get_by_card_id(cid))
                    .map(|c| c.name.as_str());
                penguinstone::services::session::record_game_end_with_hero(
                    placement,
                    hero_card_id.as_deref(),
                    hero_name,
                );
                penguinstone::services::session::clear_counters();
                penguinstone::services::minion_pool::game_ended();

                // Drop any simulation pending from the final combat.
                sim_wiring.pending = None;
                sim_wiring.game_id = None;

                // Send GameEnded to hide overlay
                let _ = ui_tx.send_blocking(UiCommand::Game(GameCommand::Ended));
            }

            StateChange::TurnAdvanced(turn) => {
                let _ = ui_tx.send_blocking(UiCommand::Game(GameCommand::TurnChanged(turn)));
            }

            StateChange::HeroSelectionStarted => {
                let _ = ui_tx.send_blocking(UiCommand::Game(GameCommand::HeroSelectionStarted));
            }

            StateChange::RecruitStarted => {
                // `GameState.DebugPrintPower()` flips back to Recruit once combat
                // resolves. Only dispatch a pending sim if BOTH sides are genuinely
                // dispatch-ready; never ship a `7 vs 0` fake 100% win or leave
                // the panel stuck on "Simulating…".
                if let Some(pending) = sim_wiring.pending.take() {
                    let opp_name = controller
                        .state()
                        .display_name_for(pending.opponent_id)
                        .unwrap_or_else(|| format!("player {}", pending.opponent_id));
                    match build_battle_input(controller.state(), Some(pending.opponent_id)) {
                        Ok(input) if is_dispatch_ready(&input) => {
                            info!(
                                "Dispatching final combat simulation vs {} (turn {}) before Recruit flip",
                                opp_name, pending.turn
                            );
                            debug!(
                                "Combat sim input vs {}: {}",
                                opp_name,
                                sim_input_summary(&input)
                            );
                            dispatch_odds_sim(sim_wiring, input, opp_name, ui_tx);
                        }
                        _ => {
                            debug!(
                                "Combat ended before both boards were ready (turn {}) — clearing pending odds",
                                pending.turn
                            );
                            let _ = ui_tx.send_blocking(UiCommand::Odds(
                                OddsCommand::TransientFailed {
                                    opponent_name: opp_name,
                                },
                            ));
                        }
                    }
                }
                let _ = ui_tx.send_blocking(UiCommand::Game(GameCommand::RecruitStarted));
            }

            StateChange::WatchedCombatEnded => {
                let _ = ui_tx.send_blocking(UiCommand::Game(GameCommand::WatchedCombatEnded));
            }

            StateChange::OddsRerun { opponent_id, turn } => {
                // Never run a mid-combat odds rerun after `GameState` has flipped
                // back to Recruit — by then `controller.state()` holds Bob's new
                // tavern shop minions (`player=13`) instead of the combat board!
                if !sim_wiring.reruns_enabled
                    || opponent_id <= 0
                    || controller.state().phase() != penguinstone::core::game_state::BgPhase::Combat
                {
                    debug!(
                        "Rerun trigger ignored (enabled {}, opponent {opponent_id}, phase {:?})",
                        sim_wiring.reruns_enabled,
                        controller.state().phase()
                    );
                    continue;
                }
                let opponent_name = controller
                    .state()
                    .display_name_for(opponent_id)
                    .unwrap_or_else(|| format!("player {opponent_id}"));
                match build_battle_input(controller.state(), Some(opponent_id)) {
                    Ok(rerun_input) if is_dispatch_ready(&rerun_input) => {
                        info!(
                            "Dispatching mid-combat odds rerun vs {} (turn {}): {}",
                            opponent_name,
                            turn,
                            sim_input_summary(&rerun_input)
                        );
                        // Upgrade the stored combat-start board ONLY if this PowerTaskList
                        // snapshot has strictly more minions (recovers full 7-minion starting
                        // boards when GameState finished combat deaths before Retry 2 ran).
                        if let Some(game_id) = sim_wiring.game_id.as_deref() {
                            penguinstone::services::opponent_board::record_opponent_board_if_fuller(
                                &sim_wiring.boards,
                                &rerun_input,
                                game_id,
                                opponent_id,
                                turn,
                            );
                        }
                        tokio::spawn(run_simulation_task(
                            Arc::clone(&sim_wiring.simulator),
                            rerun_input,
                            opponent_name.clone(),
                            ui_tx.clone(),
                            sim_wiring.next_odds_generation(),
                            Arc::clone(&sim_wiring.latest_odds_generation),
                        ));
                    }
                    Ok(incomplete) => {
                        debug!(
                            "Mid-combat rerun skipped vs {} (not dispatch-ready): {}",
                            opponent_name,
                            sim_input_summary(&incomplete)
                        );
                    }
                    Err(e) => {
                        debug!(
                            "Mid-combat rerun skipped vs {} (turn {}): {e}",
                            opponent_name, turn
                        );
                    }
                }
            }

            StateChange::CombatStarted {
                next_opponent_id,
                is_catchup,
            } => {
                // Catch-up combat: capture the opponent's board snapshot into
                // memory (data layer) so hovering shows the board from the
                // last replayed combat — no simulation, no UI combat flip.
                if is_catchup {
                    if let Some(opponent_id) = next_opponent_id {
                        let turn = controller.state().bg_turn().max(0) as u32;
                        match try_catchup_snapshot(
                            controller.state(),
                            sim_wiring,
                            opponent_id,
                            turn,
                        ) {
                            CatchupSnapshotOutcome::Captured => {
                                // Supersede any earlier deferred attempt for
                                // this player (later combat = fresher board).
                                deferred_catchup_captures.retain(|(p, _)| *p != opponent_id);
                            }
                            CatchupSnapshotOutcome::Incomplete(e) => {
                                debug!(
                                    "Catchup opponent board incomplete vs {opponent_id} (turn {turn}): {e} — deferred"
                                );
                                deferred_catchup_captures.retain(|(p, _)| *p != opponent_id);
                                deferred_catchup_captures.push((opponent_id, turn));
                            }
                        }
                    }
                    continue;
                }

                let _ = ui_tx.send_blocking(UiCommand::Game(GameCommand::CombatStarted));

                // Only if we have the opponent ID
                if let Some(opponent_id) = next_opponent_id {
                    let turn = controller.state().bg_turn().max(0) as u32;
                    // Always defer the initial combat snapshot by COMBAT_SIM_RETRY_DELAYS[0]
                    // so Bob's leftover shop minions finish moving to REMOVEDFROMGAME and
                    // the opponent's full combat board spawns into PLAY first.
                    debug!(
                        "Scheduling combat simulation vs player {} (turn {}) in {:?}",
                        opponent_id, turn, COMBAT_SIM_RETRY_DELAYS[0]
                    );
                    sim_wiring.pending = Some(PendingCombatSim {
                        opponent_id,
                        turn,
                        failed_retries: 0,
                        next_retry_at: Instant::now() + COMBAT_SIM_RETRY_DELAYS[0],
                    });
                }
            }

            StateChange::HeroChoicesAvailable { choices } => {
                let _ = ui_tx.send_blocking(UiCommand::HeroPicking(
                    HeroPickingCommand::ChoicesAvailable {
                        choices: choices.clone(),
                    },
                ));

                // Spawn async task to fetch hero stats from API
                let tx_clone = ui_tx.clone();
                let card_db_clone = Arc::clone(&card_db);
                let client_clone = Arc::clone(&hsreplay_client);
                tokio::spawn(async move {
                    fetch_hero_stats(choices, tx_clone, card_db_clone, client_clone).await;
                });
            }

            StateChange::HeroRerolled { entity_id, card_id } => {
                let name = card_db
                    .get_by_card_id(&card_id)
                    .map(|c| c.name.clone())
                    .unwrap_or_else(|| card_id.clone());
                let tx_clone = ui_tx.clone();
                tokio::spawn(async move {
                    let svc = penguinstone::services::bg_hero_stats::BgHeroStatsService::global();
                    svc.ensure_loaded(false).await;
                    let stats = svc.lookup(&card_id);
                    let _ = tx_clone
                        .send(UiCommand::HeroPicking(HeroPickingCommand::HeroRerolled {
                            entity_id,
                            card_id,
                            name,
                            stats,
                        }))
                        .await;
                });
            }

            StateChange::HeroSelected { entity_id, card_id } => {
                let _ = ui_tx.send_blocking(UiCommand::HeroPicking(HeroPickingCommand::Selected {
                    entity_id,
                    card_id,
                }));
            }

            StateChange::OpponentListUpdated {
                player_numbers,
                player_names,
            } => {
                let _ = ui_tx.send_blocking(UiCommand::Opponent(OpponentCommand::ListUpdated {
                    player_numbers,
                    player_names,
                }));
            }

            StateChange::LocalPlayerIdentified {
                entity_id: _,
                account_hi,
                account_lo,
            } => {
                // Set up HSReplay client with account IDs for trial token activation
                let client_clone = Arc::clone(&hsreplay_client);
                tokio::spawn(async move {
                    client_clone.set_account_ids(account_hi, account_lo).await;
                });
            }

            StateChange::PlayerHealthChanged {
                player_number: _,
                health: _,
            } => {
                // Health changes are tracked in GameState but not currently sent to UI
                // This could be added to UiMessage if we want to display health overlays
            }
        }
    }

    // Special handling for HeroChoicesAvailable that needs the original choices
    // (This is handled above in the StateChange match, but kept here as comment for clarity)
    // The hero_choices capture above is now unused since we get choices from StateChange
    let _ = hero_choices; // Suppress unused warning

    if controller.is_catchup() {
        // Retry deferred catch-up snapshot captures with the fresher
        // (historical) state — opponent-side tags arrive a few lines late.
        // Incomplete boards stay deferred until they resolve; silent.
        retry_deferred_catchup_captures(controller.state(), sim_wiring, deferred_catchup_captures);
    } else {
        // Post-catch-up: stale deferred attempts would snapshot the CURRENT
        // (wrong-turn) boards; drop them.
        deferred_catchup_captures.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use penguinstone::core::game_state::{BgPhase, BgPlayer};
    use penguinstone::core::game_tag::GameTag;
    use penguinstone::services::sim_mapper::SimMapperError;

    /// Fixture mirroring the real-game log: local player plus an opponent
    /// whose `player_number` is still the placeholder hero entity id (607).
    /// The `PLAYER_ID` tag for player number 5 has not arrived yet, so
    /// `player_by_number(5)` fails — exactly the diagnosed bug.
    fn state_before_player_id() -> GameState {
        let mut state = GameState::new();
        state.set_battlegrounds(true);
        state.set_phase(BgPhase::Combat);
        state.set_bg_turn(1);

        state.add_player(BgPlayer {
            entity_id: 2,
            player_number: 1,
            is_local: true,
            hero_entity_id: Some(10),
            hero_card_id: Some("TB_BaconShop_HERO_11".into()),
            name: "LocalTester".into(),
            ..Default::default()
        });
        state.add_player(BgPlayer {
            entity_id: 3,
            player_number: 607, // placeholder until PLAYER_ID arrives
            is_local: false,
            hero_entity_id: Some(607),
            hero_card_id: Some("TB_BaconShop_HERO_22".into()),
            name: "OpponentTest".into(),
            ..Default::default()
        });

        let entities = state.entities_mut();
        for (id, controller) in [(10, 2), (607, 3)] {
            let hero = entities.get_or_create(id);
            hero.set_card_id("HERO_CARD");
            hero.set_tag(GameTag::Zone, 1); // ZONE_PLAY
            hero.set_tag(GameTag::Controller, controller);
        }

        // One viable minion per side so the built input passes
        // `is_dispatch_ready` (the dispatch-retry contract).
        for (id, controller, pos, atk) in [(30, 2, 1, 2), (31, 3, 1, 3)] {
            let minion = entities.get_or_create(id);
            minion.set_card_id("BG_TEST_MINION");
            minion.set_tag(GameTag::CardId, 4); // CARDTYPE MINION
            minion.set_tag(GameTag::Zone, 1); // ZONE_PLAY
            minion.set_tag(GameTag::ZonePosition, pos);
            minion.set_tag(GameTag::Controller, controller);
            minion.set_tag(GameTag::Atk, atk);
            minion.set_tag(GameTag::Health, 4);
        }

        state.set_local_player_id(2);
        state
    }

    /// Void the boards entirely (no viable minion on either side) — mirrors
    /// the mid-scrub combat-transition state that produced guaranteed-loss
    /// inputs.
    fn strip_minions(mut state: GameState) -> GameState {
        for id in [30, 31] {
            if let Some(m) = state.entities_mut().get_mut(id) {
                m.set_tag(GameTag::Atk, 0);
                m.set_tag(GameTag::Health, 0);
            }
        }
        state
    }

    fn player_id_arrives(mut state: GameState) -> GameState {
        state
            .player_by_number_mut(607)
            .expect("placeholder opponent exists")
            .player_number = 5;
        state
    }

    fn pending_sim() -> PendingCombatSim {
        PendingCombatSim {
            opponent_id: 5,
            turn: 1,
            failed_retries: 0,
            next_retry_at: Instant::now(),
        }
    }

    #[test]
    fn retry_succeeds_on_attempt_two_after_player_number_arrives() {
        let pending = pending_sim();

        // Attempt 1: player number 5 not set yet -> snapshot must fail and
        // stay pending (no dispatch).
        let state = state_before_player_id();
        let outcome = attempt_pending_combat_sim(&pending, &state);
        let CombatSimAttempt::RetryIn(delay) = outcome else {
            panic!("expected first retry, got {outcome:?}")
        };
        assert_eq!(delay, COMBAT_SIM_RETRY_DELAYS[1]);

        // Between attempts the PLAYER_ID tag change arrives.
        let state = player_id_arrives(state);

        // Attempt 2: simulation input resolves -> dispatched.
        let pending = PendingCombatSim {
            failed_retries: 1,
            ..pending_sim()
        };
        let outcome = attempt_pending_combat_sim(&pending, &state);
        let CombatSimAttempt::Dispatch(battle_input, opponent_name) = outcome else {
            panic!("expected dispatch on attempt 2, got {outcome:?}")
        };
        assert_eq!(opponent_name, "OpponentTest");
        assert!(battle_input.get("playerBoard").is_some());
        assert!(battle_input.get("opponentBoard").is_some());
    }

    #[test]
    fn retry_schedule_gives_up_after_three_extra_attempts() {
        let state = state_before_player_id(); // player number never arrives

        let mut pending = pending_sim();

        // Attempts 1..=2: each failure schedules the next retry. The initial
        // attempt at combat start already consumed COMBAT_SIM_RETRY_DELAYS[0]
        // when the entry was armed in `process_and_dispatch`.
        for expected_delay in &COMBAT_SIM_RETRY_DELAYS[1..] {
            let outcome = attempt_pending_combat_sim(&pending, &state);
            let CombatSimAttempt::RetryIn(delay) = outcome else {
                panic!("expected retry, got {outcome:?}")
            };
            assert_eq!(delay, *expected_delay);
            pending.failed_retries += 1;
        }

        // Attempt 3: schedule exhausted -> give up.
        let outcome = attempt_pending_combat_sim(&pending, &state);
        assert!(
            matches!(outcome, CombatSimAttempt::GiveUp),
            "expected give-up, got {outcome:?}"
        );
    }

    #[test]
    fn incomplete_input_waits_within_the_retry_budget() {
        // Player number has arrived but the boards are mid-scrubbed (no
        // viable minion) -> must NOT dispatch; stays pending.
        let state = player_id_arrives(state_before_player_id());
        let state = strip_minions(state);
        let pending = PendingCombatSim {
            failed_retries: 1,
            ..pending_sim()
        };
        let outcome = attempt_pending_combat_sim(&pending, &state);
        let CombatSimAttempt::RetryIn(delay) = outcome else {
            panic!("expected retry on incomplete input, got {outcome:?}")
        };
        assert_eq!(delay, COMBAT_SIM_RETRY_DELAYS[2]);
    }

    #[test]
    fn incomplete_input_ships_on_the_last_attempt() {
        let state = player_id_arrives(state_before_player_id());
        let state = strip_minions(state);
        let pending = PendingCombatSim {
            failed_retries: 2, // no next delay -> final attempt
            ..pending_sim()
        };
        let outcome = attempt_pending_combat_sim(&pending, &state);
        let CombatSimAttempt::Dispatch(battle_input, _) = outcome else {
            panic!("expected final-attempt dispatch, got {outcome:?}")
        };
        // Ships whatever exists, still a well-formed input, even though the
        // boards are not dispatch-ready. ACC2: the 0-health minion is now
        // treated as dead and EXCLUDED from the mapped board (a zero-stat
        // minion cannot leak into the simulator anymore).
        assert!(battle_input.get("playerBoard").is_some());
        let opp_board = battle_input["opponentBoard"]["board"].as_array().unwrap();
        assert!(
            opp_board.is_empty(),
            "dead (0-health) minions are excluded from mapped boards"
        );
    }

    #[test]
    fn dispatch_ready_input_produces_a_useful_summary_line() {
        let state = player_id_arrives(state_before_player_id());
        let input = build_battle_input(&state, Some(5)).expect("input resolves");
        assert!(super::is_dispatch_ready(&input));
        let summary = super::sim_input_summary(&input);
        assert!(
            summary.contains("local 1 minions [BG_TEST_MINION 2/4]"),
            "{summary}"
        );
        assert!(
            summary.contains("opp 1 minions [BG_TEST_MINION 3/4]"),
            "{summary}"
        );
        assert!(summary.contains("hpLeft local = 40"), "{summary}");
        assert!(summary.contains("turn 1"), "{summary}");
    }

    #[test]
    fn combat_start_failure_is_the_opponent_not_found_error() {
        // The initial failure at combat start is an OpponentNotFound error.
        // This is what the pending retry loop exists to recover from.
        let state = state_before_player_id();
        let err = build_battle_input(&state, Some(5)).unwrap_err();
        assert_eq!(err, SimMapperError::OpponentNotFound(5));
    }

    // =====================================================================
    // ACC2: stale-id guard — with overlapping dispatch generations only the
    // NEWEST result may update the odds viewmodel; the old test's double-
    // apply path led to a mixed panel.
    // =====================================================================

    #[test]
    fn superseded_generation_results_are_dropped_latest_wins() {
        use std::sync::atomic::AtomicU64;
        let latest = AtomicU64::new(0);
        latest.store(1, Ordering::SeqCst);
        assert!(odds_result_is_current(1, &latest));
        latest.store(2, Ordering::SeqCst);
        assert!(odds_result_is_current(2, &latest));
        // Generation 1 finished after generation 2 was dispatched: stale.
        assert!(!odds_result_is_current(1, &latest));
    }

    #[test]
    fn generation_monotonicity_over_overlapping_dispatches() {
        let (wiring, _boards) = in_memory_wiring();
        assert_eq!(wiring.next_odds_generation(), 1);
        assert_eq!(wiring.next_odds_generation(), 2);
        // Two overlapping "ids": re-sending the old one must fail the guard;
        // only the newest can reach the viewmodel.
        assert!(!odds_result_is_current(1, &wiring.latest_odds_generation));
        assert!(odds_result_is_current(2, &wiring.latest_odds_generation));
    }

    #[test]
    fn viewmodel_overlapping_results_last_written_wins_in_place() {
        use penguinstone::ui::odds_viewmodel::OddsViewModel;
        let mut vm = OddsViewModel::new();
        vm.set_overlay_visible(true);
        vm.on_combat_started();
        // Two rerun results arriving in dispatch order (older first):
        vm.set_result("Rhokk", 95.0, 0.0, 5.0, 8_000);
        vm.set_result("Rhokk", 60.0, 5.0, 35.0, 8_000);
        assert_eq!(vm.win_pct(), Some(60.0));
        assert_eq!(vm.tie_pct(), Some(5.0));
        assert_eq!(vm.loss_pct(), Some(35.0));
        // In-place update, no hide/flicker: still a live Result in Combat.
        assert!(vm.has_result());
        assert!(!vm.is_stale());
        assert!(vm.should_show_panel());
        // Hash changed so the panel's render loop picks up the new numbers.
        let before = vm.state_hash();
        vm.set_result("Rhokk", 60.0, 5.0, 35.0, 8_000);
        assert_eq!(before, vm.state_hash());
        vm.set_result("Rhokk", 61.0, 5.0, 34.0, 8_000);
        assert_ne!(before, vm.state_hash());
    }

    // =====================================================================
    // Fix 2: catchup deferred captures must survive across events and be
    // fulfilled at CatchupComplete (previously the pending list was a
    // function-local Vec dropped after every log event).
    // =====================================================================

    fn in_memory_wiring() -> (
        CombatSimWiring,
        Arc<penguinstone::services::opponent_board::OpponentBoards>,
    ) {
        let boards =
            Arc::new(penguinstone::services::opponent_board::OpponentBoards::new(None));
        let wiring = CombatSimWiring {
            simulator: Arc::new(tokio::sync::Mutex::new(SimulatorService::default())),
            pending: None,
            game_id: Some("game_test".into()),
            boards: Arc::clone(&boards),
            reruns_enabled: true,
            latest_odds_generation: Arc::new(AtomicU64::new(0)),
        };
        (wiring, boards)
    }

    #[test]
    fn catchup_deferred_capture_survives_and_fulfills_when_player_id_arrives() {
        let (wiring, boards) = in_memory_wiring();
        let state = state_before_player_id();
        let mut deferred: Vec<(i32, u32)> = Vec::new();

        // Catchup combat vs player number 5 — unmapped yet (placeholder 607).
        match try_catchup_snapshot(&state, &wiring, 5, 1) {
            CatchupSnapshotOutcome::Incomplete(_) => deferred.push((5, 1)),
            CatchupSnapshotOutcome::Captured => panic!("must not capture yet"),
        }

        // A later catchup event replays the PLAYER_ID tag: the per-event
        // retry (with a shared pending list) must fulfil the capture.
        let state = player_id_arrives(state);
        retry_deferred_catchup_captures(&state, &wiring, &mut deferred);

        assert!(
            deferred.is_empty(),
            "capture must be fulfilled, got {deferred:?}"
        );
        assert!(
            boards.current_snapshot(5).is_some(),
            "player 5 has a snapshot"
        );
        assert_eq!(boards.current_snapshot(5).unwrap().turn, 1);
    }

    #[test]
    fn catchup_complete_final_pass_fulfills_every_pending_snapshot() {
        let (wiring, boards) = in_memory_wiring();
        let state = state_before_player_id();
        let mut deferred: Vec<(i32, u32)> = Vec::new();

        // Both combat snapshots deferred early (player number unmapped).
        assert!(matches!(
            try_catchup_snapshot(&state, &wiring, 5, 2),
            CatchupSnapshotOutcome::Incomplete(_)
        ));
        deferred.push((5, 2));

        // At catchup completion every player number is resolved — the
        // final capture pass must fulfil every pending snapshot.
        let state = player_id_arrives(state);
        let captured = fulfill_pending_catchup_captures(&state, &wiring, &deferred);
        assert_eq!(captured, 1);
        assert!(boards.current_snapshot(5).is_some());
        assert_eq!(boards.current_snapshot(5).unwrap().turn, 2);
    }

    // =====================================================================
    // Replay-style regression test: replay the mid-game fixture exactly the
    // way run_log_loop does (CREATE_GAME pickup + per-event dispatch with a
    // SHARED deferred list), then emulate CatchupComplete's final capture
    // pass. After catchup, every opponent must have a board snapshot.
    // =====================================================================
    #[test]
    fn replay_mid_game_fixture_every_opponent_has_snapshot_after_catchup() {
        use tokio::runtime::Runtime;
        Runtime::new().unwrap().block_on(async {
            use penguinstone::services::log_parser::LogParser;
            use std::fs::File;
            use std::io::BufRead;

            let path = "tests/fixtures/mid_game_catchup_turn7.log";
            let (tx, _rx) = async_channel::unbounded();
            let mut controller = GameController::new(true);
            let card_db = Arc::new(CardDatabase::new());
            let client = Arc::new(HSReplayClient::new());
            let (mut wiring, boards) = in_memory_wiring();
            wiring.game_id = None; // only attached at CatchupComplete, like mid-game restart
            let mut pending_game_id = None;
            let mut deferred_catchup_captures: Vec<(i32, u32)> = Vec::new();

            let file = File::open(path).expect("fixture exists");
            let mut parser = LogParser::new();
            for line in std::io::BufReader::new(file).lines().map_while(Result::ok) {
                if line.contains("CREATE_GAME") {
                    let date = get_current_date();
                    if let Some(game_id) = parse_game_id_from_log_timestamp(&line, &date) {
                        // Mirror the fixed log loop: attach the game_id to the
                        // wiring the moment CREATE_GAME is parsed.
                        wiring.game_id = Some(game_id.clone());
                        wiring.boards.new_game();
                        pending_game_id = Some(game_id);
                    }
                }
                if let Some(event) = parser.parse_line(&line) {
                    process_and_dispatch(
                        &mut controller,
                        event,
                        &tx,
                        Arc::clone(&card_db),
                        Arc::clone(&client),
                        &mut pending_game_id,
                        &mut wiring,
                        &mut deferred_catchup_captures,
                    );
                }
            }

            // Emulate the CatchupComplete marker tail: attach pending game_id,
            // final capture pass, clear.
            // NOTE: depending on the fixture's PLAYER_ID ordering, snapshots may
            // be captured immediately or deferred-then-fulfilled (the deferred
            // path has dedicated unit tests above). Either way, after the final
            // capture pass every opponent must have a snapshot.
            if let Some(game_id) = pending_game_id.take()
                && wiring.game_id.as_deref() != Some(game_id.as_str())
            {
                wiring.game_id = Some(game_id);
                wiring.boards.new_game();
            }
            fulfill_pending_catchup_captures(
                controller.state(),
                &wiring,
                &deferred_catchup_captures,
            );
            deferred_catchup_captures.clear();

            let opponents = controller.state().opponent_player_numbers_by_leaderboard();
            assert!(
                opponents.len() >= 2,
                "fixture must have multiple opponents, got {opponents:?}"
            );
            for &n in &opponents {
                assert!(
                    boards.current_snapshot(n).is_some(),
                    "opponent {n} must have a snapshot after catchup"
                );
            }
        });
    }

    // =====================================================================
    // Fix 3 regression: odds panel must be visible throughout a mid-game
    // catchup → combat → recruit → combat sequence once the overlay gate is
    // properly synced on CatchupComplete. Drives the OddsViewModel state
    // machine in the same order the UI message handler does.
    // =====================================================================
    #[test]
    fn odds_panel_visible_throughout_mid_game_catchup_combat_sequence() {
        use penguinstone::ui::odds_viewmodel::{
            OddsDisplayState, OddsPhase, OddsViewModel,
        };

        let mut vm = OddsViewModel::new();

        // Mid-game restart: Hearthstone is running (gate inputs are
        // hs_running=true, bg_active=false) — panel hidden, that's correct.
        vm.set_overlay_visible(false);
        assert!(!vm.should_show_panel());

        // CatchupComplete with is_game_active=true → message handler sets
        // bg_active=true and (Bug 3 fix) calls update_odds_gate() + on_game_started().
        vm.set_overlay_visible(true);
        vm.on_game_started();
        assert!(vm.should_show_panel(), "visible after CatchupComplete");

        // Live CombatStarted → on_combat_started(): Pending in Combat phase.
        vm.on_combat_started();
        assert_eq!(vm.display_state(), &OddsDisplayState::Pending);
        assert!(vm.should_show_panel(), "visible during live combat");

        // Simulation result arrives via Computed.
        vm.set_result("Mister Clocksworth", 86.5, 11.8, 1.7, 1000);
        assert!(vm.should_show_panel(), "visible with computed odds");
        assert!(!vm.is_stale());

        // WatchedCombatEnded (PowerTaskList flip) — result goes stale-dim,
        // the panel stays shown (dimmed), never hidden.
        vm.on_watched_combat_ended();
        assert_eq!(*vm.phase(), OddsPhase::Recruit);
        assert!(vm.should_show_panel(), "stale-dim does not hide the panel");
        assert!(vm.is_stale());

        // Next combat starts: fresh Pending again, visible.
        vm.on_combat_started();
        assert!(vm.should_show_panel(), "visible for the next combat");
        assert_eq!(vm.display_state(), &OddsDisplayState::Pending);
    }
}
