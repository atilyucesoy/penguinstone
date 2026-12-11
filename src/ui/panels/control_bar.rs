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
use gtk4::{Box as GtkBox, Orientation, Window};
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
    /// Currently active guide (driven by PenguinStone Hub settings)
    active_guide: Rc<Cell<ActiveGuide>>,
    /// Opponents panel toggle (kept false — opponent boards show directly on portrait hover)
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
            .default_width(140)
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

        // Main container (kept hidden in Battlegrounds; Penguin + Turn pill lives in Constructed,
        // and all BG panels drag freely and are toggled from PenguinStone Hub).
        let container = GtkBox::new(Orientation::Horizontal, 8);
        container.add_css_class("control-bar-container");

        window.set_child(Some(&container));

        // Apply CSS
        Self::apply_css(&window);

        let _ = &viewmodel;
        let initial_guide = if crate::ui::user_layout::bg_hero_guide_visible() {
            ActiveGuide::HeroGuide
        } else {
            ActiveGuide::None
        };
        let active_guide = Rc::new(Cell::new(initial_guide));
        let opponents_expanded = Rc::new(Cell::new(false));

        // Sync Hub's Hero Guide toggle to `active_guide` so HeroPickingWindow follows Hub state
        let window_weak = window.downgrade();
        let last_rev = Rc::new(Cell::new(crate::ui::user_layout::rev()));
        let guide_sync = Rc::clone(&active_guide);

        glib::timeout_add_local(Duration::from_millis(UPDATE_INTERVAL_MS), move || {
            let Some(_win) = window_weak.upgrade() else {
                return glib::ControlFlow::Break;
            };

            let rev = crate::ui::user_layout::rev();
            if rev != last_rev.get() {
                last_rev.set(rev);
                let next = if crate::ui::user_layout::bg_hero_guide_visible() {
                    ActiveGuide::HeroGuide
                } else {
                    ActiveGuide::None
                };
                guide_sync.set(next);
            }

            glib::ControlFlow::Continue
        });

        // Window starts hidden - will be shown when game is active
        window.set_visible(false);

        Self {
            window,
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
        self.active_guide.set(guide);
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
        self.opponents_expanded.set(expanded);
    }

    /// Keep the BG control bar hidden (Penguin + Turn pill lives in Constructed;
    /// BG panels are toggled via PenguinStone Hub and dragged freely).
    pub fn show(&self) {
        self.window.set_visible(false);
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
