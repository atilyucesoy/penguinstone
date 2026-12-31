//! Turn counter panel displaying the current game turn.

use crate::i18n::trf;
use crate::ui::panel::Panel;
use crate::ui::viewmodel::GameViewModel;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Label, Orientation, Widget};
use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

/// Panel ID for the turn counter.
pub const TURN_COUNTER_PANEL_ID: &str = "turn_counter";

/// Update interval for the turn counter panel (in milliseconds).
const UPDATE_INTERVAL_MS: u64 = 250;

/// Panel displaying the current turn number.
pub struct TurnCounterPanel {
    container: GtkBox,
    label: Label,
    viewmodel: Arc<GameViewModel>,
    last_turn: Cell<u32>,
}

impl TurnCounterPanel {
    /// Create a new turn counter panel.
    pub fn new(viewmodel: Arc<GameViewModel>) -> Self {
        let container = GtkBox::new(Orientation::Vertical, 0);
        container.add_css_class("panel");
        container.add_css_class("turn-counter-panel");

        // Initialize label with current turn from viewmodel
        let initial_turn = viewmodel.turn();
        let label = Label::new(Some(&trf("Turn: {}", &[&initial_turn])));
        label.add_css_class("turn-counter-label");
        container.append(&label);

        // Panel is always visible when overlay is shown
        // (overlay visibility is managed separately based on Hearthstone running)
        container.set_visible(true);

        // Set up a periodic update timer to sync with viewmodel changes.
        // This is necessary because the panel can be recreated at any time
        // (due to overlay destroy/recreate strategy for gtk4-layer-shell reliability)
        // and we need to keep the display in sync with the backend state.
        let label_clone = label.clone();
        let viewmodel_clone = Arc::clone(&viewmodel);
        let container_weak = container.downgrade();
        let last_turn_for_timer = Cell::new(initial_turn);

        glib::timeout_add_local(Duration::from_millis(UPDATE_INTERVAL_MS), move || {
            // Check if the widget still exists using a weak reference
            let Some(container) = container_weak.upgrade() else {
                // Widget has been destroyed, stop the timer
                return glib::ControlFlow::Break;
            };

            // Additional check: if container has no parent, it's been removed
            if container.parent().is_none() {
                return glib::ControlFlow::Break;
            }

            let turn = viewmodel_clone.turn();

            // Only update label if turn changed to avoid unnecessary redraws
            if turn != last_turn_for_timer.get() {
                label_clone.set_text(&trf("Turn: {}", &[&turn]));
                last_turn_for_timer.set(turn);
            }

            glib::ControlFlow::Continue
        });

        Self {
            container,
            label,
            viewmodel,
            last_turn: Cell::new(initial_turn),
        }
    }

    /// Get the current turn from the viewmodel.
    fn current_turn(&self) -> u32 {
        self.viewmodel.turn()
    }

    /// Check if a game is active.
    fn is_game_active(&self) -> bool {
        self.viewmodel.is_game_active()
    }
}

impl Panel for TurnCounterPanel {
    fn id(&self) -> &str {
        TURN_COUNTER_PANEL_ID
    }

    fn widget(&self) -> &Widget {
        self.container.upcast_ref()
    }

    fn update(&self) {
        let turn = self.current_turn();
        let active = self.is_game_active();

        // Update visibility based on game state
        self.container.set_visible(active);

        // Only update label if turn changed
        if turn != self.last_turn.get() {
            self.label.set_text(&trf("Turn: {}", &[&turn]));
            self.last_turn.set(turn);
        }
    }
}
