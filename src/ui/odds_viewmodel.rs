//! ViewModel for the combat odds panel.
//!
//! Holds the state for displaying combat win/tie/loss odds (tickets 03/05):
//! - Live result during Combat phase (steady dim panel styling — the panel
//!   opacity never jumps to full: combat start produces no brightening flash)
//! - Last combat's result during Recruit phase, slightly dimmer
//! - Transient failures hide the panel silently for that combat
//! - Setup failures (Node.js missing) show a short visible message
//! - Minimized state (panel hidden, small restore button shown)

/// Display state of the odds panel content.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum OddsDisplayState {
    /// No simulation requested yet for this combat.
    #[default]
    Idle,
    /// Simulation running; show placeholder.
    Pending,
    /// A result is available (or a stale one is showing during Recruit).
    Result,
    /// Setup problem: show the visible error message.
    SetupError(String),
    /// Transient failure: panel hidden for this combat.
    Hidden,
}

/// Game phase relevant for odds dimming.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum OddsPhase {
    #[default]
    /// Not in game.
    None,
    /// Shopping phase: dim the last result.
    Recruit,
    /// Combat phase: full opacity live result.
    Combat,
}

/// ViewModel for the combat odds panel.
#[derive(Debug, Default)]
pub struct OddsViewModel {
    display_state: OddsDisplayState,
    phase: OddsPhase,
    opponent_name: Option<String>,
    win_pct: Option<f64>,
    tie_pct: Option<f64>,
    loss_pct: Option<f64>,
    sims: Option<u32>,
    minimized: bool,
    /// Overlay gate (single source of truth): the global visibility rule
    /// "Hearthstone running AND BG game active", tracked by the UI message
    /// handler in the same places `hs_running`/`bg_active` are updated.
    /// When false, content state (including a pending setup error) is kept
    /// but not rendered; the panel reappears when the gate reopens.
    overlay_visible: bool,
}

impl OddsViewModel {
    /// Create a new view model (idle, hidden, not in game).
    pub fn new() -> Self {
        Self::default()
    }

    /// Combat started: reset content for the new combat, keep minimize state.
    pub fn on_combat_started(&mut self) {
        self.phase = OddsPhase::Combat;
        self.display_state = OddsDisplayState::Pending;
        self.opponent_name = None;
        self.clear_result();
    }

    /// Recruit/shop phase result arrived via the phase machine: dim only
    /// from here forward (kept for compatibility / tests).
    pub fn on_recruit_started(&mut self) {
        self.phase = OddsPhase::Recruit;
        if self.display_state == OddsDisplayState::Pending {
            self.display_state = OddsDisplayState::Idle;
        }
    }

    /// The player stopped watching the combat (PowerTaskList stream flipped
    /// back to the shop): odds result goes stale-dim now, several seconds
    /// after the GameState flip. Never leave a stale "Computing odds…" banner
    /// hanging outside combat.
    pub fn on_watched_combat_ended(&mut self) {
        self.phase = OddsPhase::Recruit;
        if self.display_state == OddsDisplayState::Pending {
            self.display_state = OddsDisplayState::Idle;
        }
    }

    /// A new BG game started: clear everything except minimize state.
    pub fn on_game_started(&mut self) {
        self.phase = OddsPhase::Recruit;
        self.display_state = OddsDisplayState::Idle;
        self.clear_result();
    }

    /// The BG game ended: clear content (panel visibility is managed externally).
    pub fn on_game_ended(&mut self) {
        self.phase = OddsPhase::None;
        self.display_state = OddsDisplayState::Idle;
        self.clear_result();
    }

    /// Simulation succeeded: store the odds for the current combat.
    /// Simulation succeeded: store the odds for the current combat.
    pub fn set_result(
        &mut self,
        opponent_name: &str,
        win_pct: f64,
        tie_pct: f64,
        loss_pct: f64,
        sims: u32,
    ) {
        self.display_state = OddsDisplayState::Result;
        self.opponent_name = Some(opponent_name.to_string());
        self.win_pct = Some(win_pct);
        self.tie_pct = Some(tie_pct);
        self.loss_pct = Some(loss_pct);
        self.sims = Some(sims);
    }

    /// Setup failure (Node.js missing etc.): show a visible message.
    pub fn set_setup_error(&mut self, message: &str) {
        self.display_state = OddsDisplayState::SetupError(message.to_string());
    }

    /// Transient failure (sidecar crash/timeout/unknown cards): hide silently.
    pub fn set_transient_failed(&mut self) {
        self.display_state = OddsDisplayState::Hidden;
        self.clear_result();
    }

    /// Toggle minimize state (panel vs small restore button).
    pub fn toggle_minimized(&mut self) {
        self.minimized = !self.minimized;
    }

    /// Restore from minimized state.
    pub fn restore(&mut self) {
        self.minimized = false;
    }

    /// Whether content is currently showable in the panel/restore button
    /// (ignoring the overlay gate).
    fn content_showable(&self) -> bool {
        self.display_state != OddsDisplayState::Hidden && self.phase.is_in_game()
    }

    /// Whether the panel currently shows the color bar + numbers.
    pub fn has_result(&self) -> bool {
        self.display_state == OddsDisplayState::Result
    }

    /// The result shown comes from the previous combat (Recruit phase).
    pub fn is_stale(&self) -> bool {
        self.display_state == OddsDisplayState::Result && self.phase == OddsPhase::Recruit
    }

    /// Update the overlay gate (Hearthstone running AND BG game active).
    pub fn set_overlay_visible(&mut self, visible: bool) {
        self.overlay_visible = visible;
    }

    /// Whether the overlay gate is open.
    pub fn is_overlay_visible(&self) -> bool {
        self.overlay_visible
    }

    /// Whether the panel should be shown (main or restore button).
    pub fn should_show(&self) -> bool {
        self.overlay_visible && !self.minimized && self.content_showable()
    }

    /// Whether the main (full) panel should be shown.
    pub fn should_show_panel(&self) -> bool {
        self.should_show()
    }

    /// Whether the small restore button should be shown instead of the panel.
    pub fn should_show_restore_button(&self) -> bool {
        self.overlay_visible
            && self.minimized
            && self.display_state != OddsDisplayState::Hidden
            && self.phase.is_in_game()
    }

    /// Full state hash for the panel's change detection timer.
    pub fn state_hash(&self) -> u64 {
        let mut hash: u64 = match &self.display_state {
            OddsDisplayState::Idle => 0,
            OddsDisplayState::Pending => 1,
            OddsDisplayState::Result => 2,
            OddsDisplayState::SetupError(_) => 3,
            OddsDisplayState::Hidden => 4,
        };
        hash = (hash << 2)
            | match self.phase {
                OddsPhase::None => 0,
                OddsPhase::Recruit => 1,
                OddsPhase::Combat => 2,
            };
        // Fold in the actual values so content changes are detected.
        for v in [self.win_pct, self.tie_pct, self.loss_pct] {
            hash = hash
                .wrapping_mul(31)
                .wrapping_add(v.map(|v| (v * 10.0) as u64).unwrap_or(u64::MAX));
        }
        hash = hash
            .wrapping_mul(31)
            .wrapping_add(self.sims.unwrap_or(0) as u64);
        hash = hash
            .wrapping_mul(31)
            .wrapping_add(if self.minimized { 1 } else { 0 });
        hash = hash
            .wrapping_mul(31)
            .wrapping_add(if self.overlay_visible { 1 } else { 0 });
        hash
    }

    // Getters

    /// Current content display state.
    pub fn display_state(&self) -> &OddsDisplayState {
        &self.display_state
    }
    /// Current game phase relevant to dimming.
    pub fn phase(&self) -> &OddsPhase {
        &self.phase
    }
    /// Opponent display name for the shown (or errored) combat.
    pub fn opponent_name(&self) -> Option<&str> {
        self.opponent_name.as_deref()
    }
    /// Win rate in percent, if a result is available.
    pub fn win_pct(&self) -> Option<f64> {
        self.win_pct
    }
    /// Tie rate in percent, if a result is available.
    pub fn tie_pct(&self) -> Option<f64> {
        self.tie_pct
    }
    /// Loss rate in percent, if a result is available.
    pub fn loss_pct(&self) -> Option<f64> {
        self.loss_pct
    }
    /// Sims count of the shown result.
    pub fn sims(&self) -> Option<u32> {
        self.sims
    }
    /// Whether the panel is currently minimized.
    pub fn is_minimized(&self) -> bool {
        self.minimized
    }
    /// Whether a setup error message is currently shown.
    pub fn is_setup_error(&self) -> bool {
        matches!(self.display_state, OddsDisplayState::SetupError(_))
    }
    /// The setup error message, if one is currently shown.
    pub fn setup_error_message(&self) -> Option<&str> {
        match &self.display_state {
            OddsDisplayState::SetupError(msg) => Some(msg.as_str()),
            _ => None,
        }
    }

    fn clear_result(&mut self) {
        self.opponent_name = None;
        self.win_pct = None;
        self.tie_pct = None;
        self.loss_pct = None;
        self.sims = None;
    }
}

impl OddsPhase {
    fn is_in_game(&self) -> bool {
        !matches!(self, OddsPhase::None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_starts_idle_and_hidden_content() {
        let vm = OddsViewModel::new();
        assert_eq!(vm.display_state(), &OddsDisplayState::Idle);
        assert_eq!(vm.phase(), &OddsPhase::None);
        assert!(!vm.has_result());
        assert!(!vm.should_show());
        assert!(!vm.should_show_restore_button());
    }

    #[test]
    fn combat_start_sets_pending_with_full_opacity() {
        let mut vm = OddsViewModel::new();
        vm.set_overlay_visible(true);
        vm.on_combat_started();
        assert_eq!(vm.display_state(), &OddsDisplayState::Pending);
        assert_eq!(vm.phase(), &OddsPhase::Combat);
        assert!(vm.should_show());
        assert!(!vm.is_stale());
    }

    #[test]
    fn result_during_combat_is_live() {
        let mut vm = OddsViewModel::new();
        vm.set_overlay_visible(true);
        vm.on_combat_started();
        vm.set_result("Rhokk", 45.0, 5.0, 50.0, 8000);
        assert!(vm.has_result());
        assert!(!vm.is_stale());
        assert_eq!(vm.opponent_name(), Some("Rhokk"));
        assert_eq!(vm.win_pct(), Some(45.0));
        assert_eq!(vm.tie_pct(), Some(5.0));
        assert_eq!(vm.loss_pct(), Some(50.0));
        assert_eq!(vm.sims(), Some(8000));
    }

    #[test]
    fn recruit_phase_dims_last_result() {
        let mut vm = OddsViewModel::new();
        vm.set_overlay_visible(true);
        vm.on_combat_started();
        vm.set_result("Rhokk", 45.0, 5.0, 50.0, 8000);
        vm.on_recruit_started();
        assert!(vm.has_result());
        assert!(vm.is_stale());
        // Still visible while shopping (behind dimming)
        assert!(vm.should_show());
    }

    #[test]
    fn transient_failure_hides_panel_silently() {
        let mut vm = OddsViewModel::new();
        vm.set_overlay_visible(true);
        vm.on_combat_started();
        vm.set_result("Rhokk", 45.0, 5.0, 50.0, 8000);
        vm.set_transient_failed();
        assert_eq!(vm.display_state(), &OddsDisplayState::Hidden);
        assert!(!vm.should_show());
        assert!(!vm.has_result());
        assert!(!vm.is_setup_error());
    }

    #[test]
    fn setup_error_shows_visible_message() {
        let mut vm = OddsViewModel::new();
        vm.set_overlay_visible(true);
        vm.on_combat_started();
        vm.set_setup_error("Install Node.js for combat odds");
        assert!(vm.is_setup_error());
        assert_eq!(
            vm.setup_error_message(),
            Some("Install Node.js for combat odds")
        );
        // Panel still visible but with error content
        assert!(vm.should_show());
        assert!(!vm.has_result());
    }

    #[test]
    fn combat_start_clears_previous_error() {
        let mut vm = OddsViewModel::new();
        vm.set_setup_error("Install Node.js for combat odds");
        vm.on_combat_started();
        assert_eq!(vm.display_state(), &OddsDisplayState::Pending);
        assert!(!vm.is_setup_error());
    }

    #[test]
    fn minimize_and_restore() {
        let mut vm = OddsViewModel::new();
        vm.set_overlay_visible(true);
        vm.on_combat_started();
        vm.set_result("Rhokk", 45.0, 5.0, 50.0, 8000);

        vm.toggle_minimized();
        assert!(vm.is_minimized());
        assert!(!vm.should_show_panel());
        assert!(vm.should_show_restore_button());

        vm.restore();
        assert!(!vm.is_minimized());
        assert!(vm.should_show_panel());
        assert!(!vm.should_show_restore_button());
    }

    #[test]
    fn minimize_survives_combat_reset() {
        let mut vm = OddsViewModel::new();
        vm.set_overlay_visible(true);
        vm.on_combat_started();
        vm.toggle_minimized();
        vm.on_recruit_started();
        vm.on_combat_started();
        assert!(vm.is_minimized());
    }

    #[test]
    fn game_start_and_end_clear_content() {
        let mut vm = OddsViewModel::new();
        vm.set_overlay_visible(true);
        vm.on_combat_started();
        vm.set_result("Rhokk", 45.0, 5.0, 50.0, 8000);
        vm.on_game_ended();
        assert!(!vm.has_result());
        assert_eq!(vm.display_state(), &OddsDisplayState::Idle);

        vm.on_game_started();
        assert_eq!(vm.display_state(), &OddsDisplayState::Idle);
        assert_eq!(vm.phase(), &OddsPhase::Recruit);
    }

    #[test]
    fn no_combat_yet_rejects_showing() {
        let mut vm = OddsViewModel::new();
        vm.set_overlay_visible(true);
        vm.set_result("Rhokk", 45.0, 5.0, 50.0, 8000);
        // phase is None => not in game => don't show
        assert!(!vm.should_show());
    }

    #[test]
    fn state_hash_detects_changes() {
        let mut vm = OddsViewModel::new();
        let idle_hash = vm.state_hash();
        vm.on_combat_started();
        assert_ne!(idle_hash, vm.state_hash());
        vm.set_result("Rhokk", 45.0, 5.0, 50.0, 8000);
        let result_hash = vm.state_hash();
        vm.on_recruit_started();
        assert_ne!(result_hash, vm.state_hash());
        // Same values => stable hash
        let again = {
            let mut vm2 = OddsViewModel::new();
            vm2.on_combat_started();
            vm2.set_result("Rhokk", 45.0, 5.0, 50.0, 8000);
            vm2.on_recruit_started();
            vm2.state_hash()
        };
        vm.on_combat_started();
        vm.set_result("Rhokk", 45.0, 5.0, 50.0, 8000);
        vm.on_recruit_started();
        assert_eq!(again, vm.state_hash());
    }

    // --- Overlay gate (Fix 5) ---

    #[test]
    fn gate_off_hides_panel_even_with_result() {
        let mut vm = OddsViewModel::new();
        vm.set_overlay_visible(false);
        vm.on_combat_started();
        vm.set_result("Rhokk", 45.0, 5.0, 50.0, 8000);
        assert!(!vm.should_show_panel());
        assert!(!vm.should_show_restore_button());
    }

    #[test]
    fn gate_off_keeps_setup_error_pending_but_hidden() {
        let mut vm = OddsViewModel::new();
        vm.set_overlay_visible(false);
        vm.on_combat_started();
        vm.set_setup_error("Install Node.js for combat odds");
        assert!(!vm.should_show_panel());
        // State is preserved, only rendering is suppressed.
        assert!(vm.is_setup_error());
        assert_eq!(
            vm.setup_error_message(),
            Some("Install Node.js for combat odds")
        );
    }

    #[test]
    fn gate_reopen_shows_panel_again() {
        let mut vm = OddsViewModel::new();
        vm.on_combat_started();
        vm.set_result("Rhokk", 45.0, 5.0, 50.0, 8000);
        vm.set_overlay_visible(false);
        assert!(!vm.should_show_panel());
        vm.set_overlay_visible(true);
        assert!(vm.should_show_panel());
    }

    #[test]
    fn gate_reopen_shows_pending_setup_error_again() {
        let mut vm = OddsViewModel::new();
        vm.on_combat_started();
        vm.set_setup_error("Install Node.js");
        vm.set_overlay_visible(false);
        assert!(!vm.should_show_panel());
        vm.set_overlay_visible(true);
        assert!(vm.should_show_panel());
        assert!(vm.is_setup_error());
    }

    #[test]
    fn minimize_state_preserved_across_gate_toggles() {
        let mut vm = OddsViewModel::new();
        vm.on_combat_started();
        vm.set_result("Rhokk", 45.0, 5.0, 50.0, 8000);
        vm.toggle_minimized();
        vm.set_overlay_visible(false);
        assert!(vm.is_minimized());
        vm.set_overlay_visible(true);
        assert!(vm.is_minimized());
        assert!(!vm.should_show_panel());
        assert!(vm.should_show_restore_button());
    }

    #[test]
    fn gate_flip_detected_by_state_hash() {
        let mut vm = OddsViewModel::new();
        vm.set_overlay_visible(true);
        vm.on_combat_started();
        vm.set_result("Rhokk", 45.0, 5.0, 50.0, 8000);
        let open_hash = vm.state_hash();
        vm.set_overlay_visible(false);
        assert_ne!(open_hash, vm.state_hash());
    }

    #[test]
    fn default_gate_is_closed() {
        let vm = OddsViewModel::new();
        assert!(!vm.is_overlay_visible());
        assert!(!vm.should_show());
    }
}
