//! Control bar window displaying turn counter and guide toggle buttons.
//!
//! Positioned at the top-right of the game window, this panel provides:
//! - Turn counter showing the current game turn
//! - HG (Hero Guide) toggle button  
//! - CG (Composition Guide) toggle button
//!
//! The toggle buttons switch visibility between the hero guide and composition guide panels.
//! The active guide state can be polled via [`ControlBarWindow::active_guide()`] from the
//! main event loop to update panel visibility accordingly.

use crate::ui::viewmodel::GameViewModel;
use gdk4;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Label, Orientation, Window};
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// Update interval for the control bar (in milliseconds).
const UPDATE_INTERVAL_MS: u64 = 250;

/// Which guide panel is currently active/visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveGuide {
    /// No guide panel is visible
    #[default]
    None,
    /// Hero guide panel is active
    HeroGuide,
    /// Composition guide panel is active
    CompositionGuide,
}

/// Control bar window with turn counter and guide toggle buttons.
///
/// Uses layer-shell to appear above the game window at the top-right.
/// Provides buttons to toggle between hero guide and composition guide panels,
/// and a button to toggle the opponents panel visibility.
///
/// # Usage
///
/// The control bar manages its own button state internally. External code should
/// poll [`active_guide()`] to determine which guide panel to show, and
/// [`opponents_panel_expanded()`] to determine opponents panel visibility.
pub struct ControlBarWindow {
    /// The main window
    window: Window,
    /// Hero Guide button
    hg_button: Label,
    /// Composition Guide button
    cg_button: Label,
    /// Opponents Panel button
    op_button: Label,
    /// Currently active guide (shared with click handlers)
    active_guide: Rc<Cell<ActiveGuide>>,
    /// Whether the opponents panel is expanded (shared with click handlers)
    opponents_expanded: Rc<Cell<bool>>,
}

impl ControlBarWindow {
    /// Create a new control bar window.
    ///
    /// # Arguments
    /// * `viewmodel` - The game viewmodel for turn information
    pub fn new(viewmodel: Arc<GameViewModel>) -> Self {
        let window = Window::builder()
            .title("Battlegrounds Control")
            .decorated(false)
            .resizable(false)
            .modal(false)
            .default_width(200)
            .default_height(36)
            .build();

        // Initialize layer shell for Wayland overlay support
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("battlegrounds-tracker-control-bar");

        // Don't reserve exclusive space
        window.set_exclusive_zone(-1);

        // No keyboard focus needed (but mouse will work)
        window.set_keyboard_mode(KeyboardMode::None);

        // Position at top-right of screen initially
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Right, true);
        window.set_anchor(Edge::Bottom, false);
        window.set_anchor(Edge::Left, false);

        // Default margins (will be updated by update_geometry)
        window.set_margin(Edge::Top, 10);
        window.set_margin(Edge::Right, 20);

        window.add_css_class("control-bar-window");

        // Main container - horizontal layout
        let container = GtkBox::new(Orientation::Horizontal, 8);
        container.add_css_class("control-bar-container");

        // Turn counter label
        let initial_turn = viewmodel.turn();
        let turn_label = Label::new(Some(&format!("Turn: {}", initial_turn)));
        turn_label.add_css_class("control-bar-turn");
        container.append(&turn_label);

        // Separator
        let separator = Label::new(Some("|"));
        separator.add_css_class("control-bar-separator");
        container.append(&separator);

        let set_tip = |w: &Label, text: &str| {
            // Native GTK4 tooltip popups break clicks on X11 override-redirect windows.
            if !crate::ui::layer::using_x11() {
                w.set_tooltip_text(Some(text));
            }
        };

        // Hero Guide button
        let hg_button = Label::new(Some("HG"));
        hg_button.add_css_class("control-bar-button");
        // No "active" class by default - guides start hidden
        set_tip(&hg_button, "Hero Guide");
        container.append(&hg_button);

        // Composition Guide button
        let cg_button = Label::new(Some("CG"));
        cg_button.add_css_class("control-bar-button");
        set_tip(&cg_button, "Comp guides (opens the minion list's Comps view)");
        container.append(&cg_button);

        // Opponents Panel button
        let op_button = Label::new(Some("OP"));
        op_button.add_css_class("control-bar-button");
        set_tip(&op_button, "Opponents Panel");
        container.append(&op_button);

        // Minion list bar on/off (remembered).
        let ml_button = Label::new(Some("ML"));
        ml_button.add_css_class("control-bar-button");
        set_tip(&ml_button, "Minion list: tiers, tribes, keywords, comps");
        if !crate::ui::user_layout::minions_hidden() {
            ml_button.add_css_class("active");
        }
        container.append(&ml_button);

        // Opponents' ratings on/off (remembered).
        let mmr_button = Label::new(Some("MMR"));
        mmr_button.add_css_class("control-bar-button");
        set_tip(&mmr_button, "Opponents' ratings next to their portraits");
        if !crate::ui::user_layout::ratings_hidden() {
            mmr_button.add_css_class("active");
        }
        container.append(&mmr_button);
        {
            let click = gtk4::GestureClick::new();
            let b = mmr_button.clone();
            click.connect_released(move |_, _, _, _| {
                let hide = !crate::ui::user_layout::ratings_hidden();
                crate::ui::user_layout::set_ratings_hidden(hide);
                if hide {
                    b.remove_css_class("active");
                } else {
                    b.add_css_class("active");
                }
            });
            mmr_button.add_controller(click);
        }

        // Spell & minion counters strip on/off (remembered).
        let ct_button = Label::new(Some("CT"));
        ct_button.add_css_class("control-bar-button");
        set_tip(&ct_button, "Spell, minion, and buff counters strip");
        if !crate::ui::user_layout::bg_counters_hidden() {
            ct_button.add_css_class("active");
        }
        container.append(&ct_button);
        {
            let click = gtk4::GestureClick::new();
            let b = ct_button.clone();
            click.connect_released(move |_, _, _, _| {
                let hide = !crate::ui::user_layout::bg_counters_hidden();
                crate::ui::user_layout::set_bg_counters_hidden(hide);
                if hide {
                    b.remove_css_class("active");
                } else {
                    b.add_css_class("active");
                }
            });
            ct_button.add_controller(click);
        }

        // Layout mode: drag panels anywhere; positions are remembered.
        let layout_button = Label::new(Some("⇲"));
        layout_button.add_css_class("control-bar-button");
        set_tip(&layout_button, "Move panels (drag them, click again when done)");
        container.append(&layout_button);
        let reset_button = Label::new(Some("↺"));
        reset_button.add_css_class("control-bar-button");
        set_tip(&reset_button, "Put all panels back where they started");
        reset_button.set_visible(false);
        container.append(&reset_button);
        {
            let click = gtk4::GestureClick::new();
            let lb = layout_button.clone();
            let rb = reset_button.clone();
            click.connect_released(move |_, _, _, _| {
                let on = !crate::ui::layer::edit_mode();
                crate::ui::layer::set_edit_mode(on);
                if on {
                    lb.add_css_class("active");
                } else {
                    lb.remove_css_class("active");
                }
                rb.set_visible(on);
            });
            layout_button.add_controller(click);
            let click = gtk4::GestureClick::new();
            click.connect_released(|_, _, _, _| crate::ui::layer::reset_positions());
            reset_button.add_controller(click);
        }

        // UI size: Auto (2x on 4K) / 1x / 2x. Applied by restarting.
        let size_label = |c: Option<i32>| match c {
            None => "A".to_string(),
            Some(n) => format!("{n}x"),
        };
        let size_button = Label::new(Some(&size_label(crate::ui::user_layout::ui_scale_choice())));
        size_button.add_css_class("control-bar-button");
        set_tip(&size_button, "Panel size: A = automatic (2x on 4K), 1x, 2x. Restarts the tracker.");
        container.append(&size_button);
        {
            let click = gtk4::GestureClick::new();
            let sb = size_button.clone();
            click.connect_released(move |_, _, _, _| {
                let next = match crate::ui::user_layout::ui_scale_choice() {
                    None => Some(1),
                    Some(1) => Some(2),
                    _ => None,
                };
                crate::ui::user_layout::set_ui_scale_choice(next);
                sb.set_text(&size_label(next));
                if crate::services::updater::spawn_restart() {
                    tracing::info!("Restarting to apply panel size {:?}", next);
                    if let Some(app) = gtk4::gio::Application::default() {
                        use gtk4::prelude::ApplicationExt;
                        app.quit();
                    }
                } else if !crate::ui::layer::using_x11() {
                    sb.set_tooltip_text(Some("Panel size changes apply the next time the tracker starts."));
                }
            });
            size_button.add_controller(click);
        }

        window.set_child(Some(&container));

        // Apply CSS
        Self::apply_css(&window);

        // State tracking - shared between click handlers and struct
        // Default to None (no guide visible until user clicks a button)
        let active_guide = Rc::new(Cell::new(ActiveGuide::None));

        // HG button click handler - toggle: if active, hide; if not, show
        let hg_click = gtk4::GestureClick::new();
        let active_guide_for_hg = Rc::clone(&active_guide);
        let hg_button_for_hg = hg_button.clone();
        let cg_button_for_hg = cg_button.clone();
        let ml_for_hg = ml_button.clone();
        hg_click.connect_released(move |_, _, _, _| {
            if active_guide_for_hg.get() == ActiveGuide::HeroGuide {
                // Already active - toggle off
                active_guide_for_hg.set(ActiveGuide::None);
                hg_button_for_hg.remove_css_class("active");
                tracing::debug!("Hero Guide hidden");
            } else {
                // Not active - show it
                active_guide_for_hg.set(ActiveGuide::HeroGuide);
                hg_button_for_hg.add_css_class("active");
                cg_button_for_hg.remove_css_class("active");
                // The guides and the minion list share the right side.
                crate::ui::user_layout::set_minions_hidden(true);
                ml_for_hg.remove_css_class("active");
                tracing::debug!("Switched to Hero Guide");
            }
        });
        hg_button.add_controller(hg_click);

        // CG button click handler - toggle: if active, hide; if not, show
        let cg_click = gtk4::GestureClick::new();
        let active_guide_for_cg = Rc::clone(&active_guide);
        let hg_button_for_cg = hg_button.clone();
        let cg_button_for_cg = cg_button.clone();
        let ml_for_cg = ml_button.clone();
        cg_click.connect_released(move |_, _, _, _| {
            // Comp guides live in the minion list (Comps view, with each
            // comp's minions): open it there.
            let _ = &active_guide_for_cg;
            let _ = &cg_button_for_cg;
            if active_guide_for_cg.get() == ActiveGuide::HeroGuide {
                active_guide_for_cg.set(ActiveGuide::None);
                hg_button_for_cg.remove_css_class("active");
            }
            crate::ui::user_layout::set_minions_hidden(false);
            ml_for_cg.add_css_class("active");
            crate::ui::panels::minion_tiers::request_view("comps");
        });
        cg_button.add_controller(cg_click);

        // ML: the minion list (on/off, remembered). Showing it puts away
        // the hero/comp guide, which sits in the same spot.
        {
            let click = gtk4::GestureClick::new();
            let b = ml_button.clone();
            let guide = Rc::clone(&active_guide);
            let hg = hg_button.clone();
            let cg = cg_button.clone();
            click.connect_released(move |_, _, _, _| {
                let hide = !crate::ui::user_layout::minions_hidden();
                crate::ui::user_layout::set_minions_hidden(hide);
                if hide {
                    b.remove_css_class("active");
                } else {
                    b.add_css_class("active");
                    guide.set(ActiveGuide::None);
                    hg.remove_css_class("active");
                    cg.remove_css_class("active");
                }
            });
            ml_button.add_controller(click);
        }

        // State tracking for opponents panel - starts collapsed (matching opponent_list behavior)
        let opponents_expanded = Rc::new(Cell::new(false));

        // OP button click handler - toggle opponents panel visibility
        let op_click = gtk4::GestureClick::new();
        let opponents_expanded_for_op = Rc::clone(&opponents_expanded);
        let op_button_for_op = op_button.clone();
        op_click.connect_released(move |_, _, _, _| {
            let currently_expanded = opponents_expanded_for_op.get();
            let new_state = !currently_expanded;
            opponents_expanded_for_op.set(new_state);

            if new_state {
                op_button_for_op.add_css_class("active");
                tracing::debug!("Opponents Panel expanded");
            } else {
                op_button_for_op.remove_css_class("active");
                tracing::debug!("Opponents Panel collapsed");
            }
        });
        op_button.add_controller(op_click);

        // Set up periodic update timer for turn counter
        let turn_label_clone = turn_label.clone();
        let viewmodel_clone = Arc::clone(&viewmodel);
        let window_weak = window.downgrade();
        let last_turn = Rc::new(Cell::new(initial_turn));

        glib::timeout_add_local(Duration::from_millis(UPDATE_INTERVAL_MS), move || {
            // Check if the window still exists
            let Some(_win) = window_weak.upgrade() else {
                return glib::ControlFlow::Break;
            };

            let turn = viewmodel_clone.turn();
            if turn != last_turn.get() {
                turn_label_clone.set_text(&format!("Turn: {}", turn));
                last_turn.set(turn);
            }

            glib::ControlFlow::Continue
        });

        // Window starts hidden - will be shown when game is active
        window.set_visible(false);

        Self {
            window,
            hg_button,
            cg_button,
            op_button,
            active_guide,
            opponents_expanded,
        }
    }

    /// Get the currently active guide.
    pub fn active_guide(&self) -> ActiveGuide {
        self.active_guide.get()
    }

    /// Set the active guide programmatically.
    pub fn set_active_guide(&self, guide: ActiveGuide) {
        if self.active_guide.get() != guide {
            self.active_guide.set(guide);
            match guide {
                ActiveGuide::None => {
                    self.hg_button.remove_css_class("active");
                    self.cg_button.remove_css_class("active");
                }
                ActiveGuide::HeroGuide => {
                    self.hg_button.add_css_class("active");
                    self.cg_button.remove_css_class("active");
                }
                ActiveGuide::CompositionGuide => {
                    self.cg_button.add_css_class("active");
                    self.hg_button.remove_css_class("active");
                }
            }
        }
    }

    /// Reset the active guide to default (None - no guide visible).
    /// Call this when a new game starts.
    pub fn reset_to_default(&self) {
        self.set_active_guide(ActiveGuide::None);
    }

    /// Get whether the opponents panel is expanded.
    pub fn opponents_panel_expanded(&self) -> bool {
        self.opponents_expanded.get()
    }

    /// Set the opponents panel expanded state programmatically.
    pub fn set_opponents_panel_expanded(&self, expanded: bool) {
        if self.opponents_expanded.get() != expanded {
            self.opponents_expanded.set(expanded);
            if expanded {
                self.op_button.add_css_class("active");
            } else {
                self.op_button.remove_css_class("active");
            }
        }
    }

    /// Show the control bar window.
    pub fn show(&self) {
        self.window.set_visible(true);
    }

    /// Hide the control bar window.
    pub fn hide(&self) {
        self.window.set_visible(false);
    }

    /// Check if the window is visible.
    pub fn is_visible(&self) -> bool {
        self.window.is_visible()
    }

    /// Update position based on Hearthstone window geometry.
    ///
    /// Positions the control bar at the top-right of the game window.
    ///
    /// # Arguments
    /// * `game_x` - X coordinate of the game window
    /// * `game_y` - Y coordinate of the game window
    /// * `game_width` - Width of the game window
    /// * `_game_height` - Height of the game window (unused)
    pub fn update_geometry(&self, game_x: i32, game_y: i32, game_width: u32, _game_height: u32) {
        tracing::debug!(
            "Updating control bar position for game window at ({}, {}) size {}x{}",
            game_x,
            game_y,
            game_width,
            _game_height,
        );

        // Get display
        let Some(display) = gdk4::Display::default() else {
            tracing::debug!("No default display available");
            return;
        };
        let monitors = display.monitors();

        // Find the monitor that contains the game window
        for i in 0..monitors.n_items() {
            if let Some(item) = monitors.item(i)
                && let Ok(monitor) = item.downcast::<gdk4::Monitor>()
            {
                let mon_geom = monitor.geometry();

                // Check if game window's top-left is on this monitor
                if game_x >= mon_geom.x()
                    && game_x < mon_geom.x() + mon_geom.width()
                    && game_y >= mon_geom.y()
                    && game_y < mon_geom.y() + mon_geom.height()
                {
                    // Calculate margins relative to monitor edges
                    // Position at top-right of the game window
                    let game_right = game_x + game_width as i32;
                    let monitor_right = mon_geom.x() + mon_geom.width();
                    let margin_right = monitor_right - game_right + 20; // 20px inside from right edge
                    let margin_top = game_y - mon_geom.y() + 10; // 10px down from top

                    tracing::debug!(
                        "Setting control bar to monitor {} with margins (top={}, right={})",
                        i,
                        margin_top,
                        margin_right
                    );

                    self.window.set_monitor(&monitor);
                    self.window.set_margin(Edge::Top, margin_top);
                    self.window.set_margin(Edge::Right, margin_right);
                    return;
                }
            }
        }

        // Fallback: use default margins
        tracing::debug!("Could not find monitor for game window, using default margins");
        self.window.set_margin(Edge::Top, 10);
        self.window.set_margin(Edge::Right, 20);
    }

    /// Get the underlying window (for testing/debugging).
    pub fn window(&self) -> &Window {
        &self.window
    }

    /// Apply CSS styling for the control bar.
    fn apply_css(window: &Window) {
        let css = gtk4::CssProvider::new();
        css.load_from_string(
            r#"
            .control-bar-window {
                background-color: transparent;
            }

            .control-bar-container {
                background-color: rgba(20, 20, 30, 0.95);
                border-radius: 6px;
                padding: 6px 12px;
            }

            .control-bar-turn {
                color: #ffffff;
                font-weight: bold;
                font-size: 13px;
            }

            .control-bar-separator {
                color: #666666;
            }

            .control-bar-button {
                color: #888888;
                font-size: 12px;
                font-weight: 600;
                padding: 2px 8px;
                border-radius: 4px;
                background-color: rgba(40, 40, 60, 0.6);
            }

            .control-bar-button:hover {
                background-color: rgba(60, 60, 80, 0.8);
                color: #cccccc;
            }

            .control-bar-button.active {
                background-color: rgba(100, 100, 140, 0.8);
                color: #ffffff;
            }
            "#,
        );

        gtk4::style_context_add_provider_for_display(
            &WidgetExt::display(window),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
