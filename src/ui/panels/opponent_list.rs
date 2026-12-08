//! Opponent list window showing all opponents with hover-to-view boards.
//!
//! This is a standalone layer-shell window (not part of the main overlay) that
//! displays a list of opponents during combat/recruit phases.
//! When the user hovers over an opponent in the list, their last-seen board
//! snapshot (log-derived) is shown in the opponent board popup.

use gtk4::prelude::*;
use gtk4::{Box as GtkBox, EventControllerMotion, Label, Orientation, Window};
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use tracing::{debug, info};

/// Panel ID for the opponent list.
pub const OPPONENT_LIST_PANEL_ID: &str = "opponent_list";

/// Information about an opponent for display.
#[derive(Clone, Debug)]
pub struct OpponentInfo {
    /// Player number (1-8, stable identifier).
    pub player_number: i32,
    /// Display name (hero name or player name).
    pub display_name: String,
    /// Hero card ID (for resolving to proper name).
    pub hero_card_id: Option<String>,
    /// Whether at least one board snapshot was recorded this game
    /// (log-derived; drives the popup-available indicator).
    pub has_snapshot: bool,
    /// Current leaderboard position (1-8).
    pub leaderboard_place: i32,
    /// Whether the player is eliminated (dead).
    pub is_eliminated: bool,
}

/// Callback type for hover events.
/// Parameters: Option<(opponents_info, …)>, cursor_x, cursor_y
pub type HoverCallback = Box<dyn Fn(Option<OpponentInfo>, i32, i32) + 'static>;

/// Game window geometry: (x, y, width, height).
pub type GameGeometry = Option<(i32, i32, u32, u32)>;

/// Standalone window displaying the list of opponents with hover-to-view board popups.
///
/// Uses layer-shell to appear above the game window. Unlike the main overlay,
/// this window is NOT click-through - users can hover over items.
///
/// The toggle button for this panel is located in the [`ControlBarWindow`] (top-right).
/// The panel itself still appears on the top-left of the game window.
pub struct OpponentListWindow {
    window: Window,
    list_box: GtkBox,
    /// Main container with background styling.
    container: GtkBox,
    /// Container for content (header + list) that can be shown/hidden.
    content_box: GtkBox,
    /// Whether the panel content is expanded (visible).
    is_expanded: Rc<Cell<bool>>,
    /// Whether the app wants the panel shown (X11 maps it only when expanded).
    wants_visible: Rc<Cell<bool>>,
    /// Current opponent list, keyed by player number.
    opponents: Rc<RefCell<HashMap<i32, OpponentInfo>>>,
    /// Callback when user hovers over an opponent.
    hover_callback: Rc<RefCell<Option<HoverCallback>>>,
    /// Currently hovered opponent player number.
    current_hover: Rc<RefCell<Option<i32>>>,
    /// Game window geometry for popup positioning.
    game_geometry: Rc<RefCell<GameGeometry>>,
}

impl OpponentListWindow {
    /// Create a new opponent list window.
    ///
    /// The window starts hidden and should be shown via `show()` when a game is active.
    pub fn new() -> Self {
        let window = Window::builder()
            .title("Opponents")
            .decorated(false)
            .resizable(false)
            .modal(false)
            .default_width(200)
            .default_height(300)
            .build();

        // Initialize layer shell for Wayland overlay support
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("battlegrounds-tracker-opponents");

        // Don't reserve exclusive space
        window.set_exclusive_zone(-1);

        // No keyboard focus needed
        window.set_keyboard_mode(KeyboardMode::None);

        // Position on the top-left side of the screen
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Bottom, false);
        window.set_anchor(Edge::Right, false);

        // Margin from edges (top-left corner positioning)
        // Use 20px left margin to match control bar's 20px right margin
        window.set_margin(Edge::Top, 10);
        window.set_margin(Edge::Left, 20);

        // Window is transparent, the container has the actual background
        window.add_css_class("opponent-list-window");

        // Main container with the styled background
        // Toggle button is now in ControlBarWindow (top-right), but this panel
        // still appears on the top-left of the game window
        let container = GtkBox::new(Orientation::Vertical, 4);
        container.add_css_class("opponent-list-panel");
        // Start collapsed (no expanded class = transparent/hidden)
        container.set_margin_top(8);
        container.set_margin_bottom(8);
        container.set_margin_start(8);
        container.set_margin_end(8);

        // Content box (header + list) - visibility controlled externally via set_expanded()
        let content_box = GtkBox::new(Orientation::Vertical, 2);
        content_box.add_css_class("opponent-list-content");
        content_box.set_visible(false); // Start collapsed

        // Header
        let header = Label::new(Some("Opponents"));
        header.add_css_class("opponent-list-header");
        content_box.append(&header);

        // List of opponents
        let list_box = GtkBox::new(Orientation::Vertical, 2);
        list_box.add_css_class("opponent-list");
        content_box.append(&list_box);

        container.append(&content_box);

        window.set_child(Some(&container));
        window.set_visible(false);

        // Toggle state - starts collapsed (content hidden)
        // This is now controlled externally via set_expanded() from ControlBarWindow
        let is_expanded: Rc<Cell<bool>> = Rc::new(Cell::new(false));

        let opponents: Rc<RefCell<HashMap<i32, OpponentInfo>>> =
            Rc::new(RefCell::new(HashMap::new()));
        let hover_callback: Rc<RefCell<Option<HoverCallback>>> = Rc::new(RefCell::new(None));
        let current_hover: Rc<RefCell<Option<i32>>> = Rc::new(RefCell::new(None));
        let game_geometry: Rc<RefCell<GameGeometry>> = Rc::new(RefCell::new(None));

        Self {
            window,
            list_box,
            container,
            content_box,
            is_expanded,
            wants_visible: Rc::new(Cell::new(false)),
            opponents,
            hover_callback,
            current_hover,
            game_geometry,
        }
    }

    /// Show the opponent list window.
    pub fn show(&self) {
        self.wants_visible.set(true);
        // Collapsed, this window is fully transparent. X11 windows can't
        // rely on transparency (it renders black on some setups), so in
        // X11 mode only map it while expanded.
        if crate::ui::layer::backend() == crate::ui::layer::Backend::X11 && !self.is_expanded.get() {
            debug!("Opponent list collapsed: not mapping in X11 mode");
            self.window.set_visible(false);
            return;
        }
        info!("Showing opponent list window");
        self.window.present();
    }

    /// Hide the opponent list window.
    pub fn hide(&self) {
        debug!("Hiding opponent list window");
        self.wants_visible.set(false);
        self.window.set_visible(false);
    }

    /// Check if the window is visible.
    pub fn is_visible(&self) -> bool {
        self.window.is_visible()
    }

    /// Set the callback for hover events.
    ///
    /// The callback receives:
    /// - `Some((opponent_info,))` when hovering over an opponent (the popup
    ///   resolves the board snapshot itself, via player number)
    /// - `None` when leaving all opponents
    /// - Cursor x, y coordinates (legacy; the popup positions top-center)
    pub fn set_hover_callback<F>(&self, callback: F)
    where
        F: Fn(Option<OpponentInfo>, i32, i32) + 'static,
    {
        *self.hover_callback.borrow_mut() = Some(Box::new(callback));
    }

    /// Update the opponent list.
    ///
    /// Called when opponent data changes (leaderboard updates, eliminations,
    /// etc.). Snapshot availability comes from `has_snapshot` computed by the
    /// caller from the log-derived board memory.
    /// The opponent currently at a leaderboard place (1-8), if any. The
    /// in-game portrait column is ordered by place, so portrait N is
    /// place N (your own portrait has no entry here).
    pub fn opponent_at_place(&self, place: i32) -> Option<OpponentInfo> {
        self.opponents
            .borrow()
            .values()
            .find(|o| o.leaderboard_place == place)
            .cloned()
    }

    /// The opponent with this player id (the hero's PLAYER_ID tag).
    pub fn opponent_by_player(&self, player_number: i32) -> Option<OpponentInfo> {
        self.opponents
            .borrow()
            .values()
            .find(|o| o.player_number == player_number)
            .cloned()
    }

    pub fn update_opponents(&self, opponents: Vec<OpponentInfo>) {
        info!("Updating opponent list with {} opponents", opponents.len());

        // Update stored opponents (fresh data wins; snapshots live in the
        // board memory, not here).
        {
            let mut stored = self.opponents.borrow_mut();
            stored.clear();
            for opp in &opponents {
                stored.insert(opp.player_number, opp.clone());
            }
        }

        // Rebuild the UI list
        self.rebuild_list(&opponents);
    }

    /// Clear the opponent list (e.g., on game end).
    pub fn clear(&self) {
        debug!("Clearing opponent list");
        self.opponents.borrow_mut().clear();
        while let Some(child) = self.list_box.first_child() {
            self.list_box.remove(&child);
        }
    }

    /// Position the window relative to a monitor.
    ///
    /// # Arguments
    /// * `monitor` - The monitor to position on
    /// * `margin_top` - Margin from the top edge
    /// * `margin_left` - Margin from the left edge
    pub fn set_position(&self, monitor: &gdk4::Monitor, margin_top: i32, margin_left: i32) {
        self.window.set_monitor(monitor);
        self.window.set_margin(Edge::Top, margin_top);
        self.window.set_margin(Edge::Left, margin_left);
    }

    /// Update position based on Hearthstone window geometry.
    ///
    /// Positions the opponent list on the top-left side of the game window.
    /// Also stores the game geometry for popup positioning.
    ///
    /// # Arguments
    /// * `game_x` - X coordinate of the game window
    /// * `game_y` - Y coordinate of the game window
    /// * `game_width` - Width of the game window
    /// * `game_height` - Height of the game window
    pub fn update_geometry(&self, game_x: i32, game_y: i32, game_width: u32, game_height: u32) {
        debug!(
            "Updating opponent list position for game window at ({}, {}) size {}x{}",
            game_x, game_y, game_width, game_height
        );

        // Store game geometry for popup positioning
        *self.game_geometry.borrow_mut() = Some((game_x, game_y, game_width, game_height));

        // Get display - use default display since window may not have a surface yet
        let Some(display) = gdk4::Display::default() else {
            debug!("No default display available");
            return;
        };
        let monitors = display.monitors();

        // Find the monitor that contains the game window's top-left corner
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
                    // Position list at the top-left corner of the game window
                    // Use 20px to match control bar's 20px right margin
                    let margin_left = game_x - mon_geom.x() + 20; // 20px inside game window from left
                    let margin_top = game_y - mon_geom.y() + 10; // 10px from top of game

                    debug!(
                        "Setting opponent list to monitor {} with margins (top={}, left={})",
                        i, margin_top, margin_left
                    );

                    self.window.set_monitor(&monitor);
                    self.window.set_margin(Edge::Top, margin_top);
                    self.window.set_margin(Edge::Left, margin_left);
                    return;
                }
            }
        }

        // Fallback: use absolute margins if we can't find the right monitor
        debug!("Could not find monitor for game window, using absolute margins");
        self.window.set_margin(Edge::Top, game_y + 10);
        self.window.set_margin(Edge::Left, game_x + 20);
    }

    /// Get the stored game geometry for popup positioning.
    ///
    /// Returns `Some((x, y, width, height))` if geometry has been set via `update_geometry()`.
    pub fn get_game_geometry(&self) -> Option<(i32, i32, u32, u32)> {
        *self.game_geometry.borrow()
    }

    /// Rebuild the UI list from opponent data.
    fn rebuild_list(&self, opponents: &[OpponentInfo]) {
        // Remove existing children
        while let Some(child) = self.list_box.first_child() {
            self.list_box.remove(&child);
        }

        // Sort by leaderboard position
        let mut sorted = opponents.to_vec();
        sorted.sort_by_key(|o| o.leaderboard_place);

        // Add a row for each opponent
        for opp in &sorted {
            let row = self.create_opponent_row(opp);
            self.list_box.append(&row);
        }
    }

    /// Create a row widget for an opponent.
    fn create_opponent_row(&self, opp: &OpponentInfo) -> GtkBox {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.add_css_class("opponent-row");
        row.set_margin_start(4);
        row.set_margin_end(4);
        row.set_margin_top(2);
        row.set_margin_bottom(2);

        // Position indicator
        let position_label = Label::new(Some(&format!("#{}", opp.leaderboard_place)));
        position_label.add_css_class("opponent-position");
        position_label.set_width_chars(3);
        row.append(&position_label);

        // Name - use display_name which should be resolved hero name
        let name_label = Label::new(Some(&opp.display_name));
        name_label.add_css_class("opponent-name");
        name_label.set_hexpand(true);
        name_label.set_halign(gtk4::Align::Start);
        name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        name_label.set_max_width_chars(18);
        row.append(&name_label);

        // Board snapshot indicator (log-derived memory)
        let board_indicator = if opp.has_snapshot {
            Label::new(Some("🪶"))
        } else {
            Label::new(Some("  "))
        };
        board_indicator.add_css_class("screenshot-indicator");
        row.append(&board_indicator);

        // Style eliminated players differently
        if opp.is_eliminated {
            row.add_css_class("opponent-eliminated");
        }

        // Add hover detection
        let motion_controller = EventControllerMotion::new();
        let player_number = opp.player_number;
        let opponents_clone = Rc::clone(&self.opponents);
        let callback_clone = Rc::clone(&self.hover_callback);
        let current_hover_clone = Rc::clone(&self.current_hover);
        let game_geometry_clone = Rc::clone(&self.game_geometry);
        let window_clone = self.window.clone();

        motion_controller.connect_enter(move |_controller, _x, _y| {
            debug!("Opponent list hover enter: player {}", player_number);
            *current_hover_clone.borrow_mut() = Some(player_number);

            if let Some(ref callback) = *callback_clone.borrow() {
                let opponents = opponents_clone.borrow();
                if let Some(opp) = opponents.get(&player_number) {
                    // Get popup position: top-center of the game window
                    let game_geom = *game_geometry_clone.borrow();
                    let (popup_x, popup_y) = Self::get_popup_position(game_geom, &window_clone);
                    callback(Some(opp.clone()), popup_x, popup_y);
                }
            }
        });

        let callback_clone2 = Rc::clone(&self.hover_callback);
        let current_hover_clone2 = Rc::clone(&self.current_hover);

        motion_controller.connect_leave(move |_controller| {
            debug!("Opponent list hover leave");
            *current_hover_clone2.borrow_mut() = None;

            if let Some(ref callback) = *callback_clone2.borrow() {
                callback(None, 0, 0);
            }
        });

        row.add_controller(motion_controller);
        row
    }

    /// Get the position for the popup window (top-center of the game window).
    ///
    /// The popup should appear in the top-center of the **game window**, as shown in the
    /// desired layout mockup. This positions it above the game board area.
    ///
    /// # Arguments
    /// * `game_geometry` - Optional game window geometry `(x, y, width, height)`
    /// * `window` - Fallback window reference if game geometry is not available
    ///
    /// Returns absolute screen coordinates.
    fn get_popup_position(
        game_geometry: Option<(i32, i32, u32, u32)>,
        window: &Window,
    ) -> (i32, i32) {
        // Popup is about as wide as the game window; use the same approximation
        let popup_width = 1343;

        // Prefer game window geometry for positioning
        if let Some((game_x, game_y, game_width, _game_height)) = game_geometry {
            // Center popup horizontally within the game window
            let popup_x = game_x + (game_width as i32 - popup_width) / 2;
            // Position close to the top of the game window
            let popup_y = game_y + 10;

            debug!(
                "get_popup_position: game window ({}, {}) width={} -> popup at ({}, {})",
                game_x, game_y, game_width, popup_x, popup_y
            );

            return (popup_x, popup_y);
        }

        // Fallback: use monitor geometry if game geometry not available
        let mut monitor_x = 0;
        let mut monitor_y = 0;
        let mut monitor_width = 1920;

        // Try to get the actual monitor the window is on
        if let Some(monitor) = crate::ui::layer::monitor_of(window) {
            let geom = monitor.geometry();
            monitor_x = geom.x();
            monitor_y = geom.y();
            monitor_width = geom.width();
        } else if let Some(surface) = window.surface() {
            let display = surface.display();
            let monitors = display.monitors();
            if let Some(item) = monitors.item(0)
                && let Ok(monitor) = item.downcast::<gdk4::Monitor>()
            {
                let geom = monitor.geometry();
                monitor_x = geom.x();
                monitor_y = geom.y();
                monitor_width = geom.width();
            }
        }

        // Position popup at top-center of the monitor (fallback)
        let popup_x = monitor_x + (monitor_width - popup_width) / 2;
        let popup_y = monitor_y + 50;

        debug!(
            "get_popup_position (fallback): monitor({}, {}) width={} -> popup at ({}, {})",
            monitor_x, monitor_y, monitor_width, popup_x, popup_y
        );

        (popup_x, popup_y)
    }

    /// Get the underlying window.
    pub fn window(&self) -> &Window {
        &self.window
    }

    /// Set the expanded state of the panel.
    ///
    /// This is called externally (from main.rs) when the OP button in the
    /// ControlBarWindow is toggled.
    pub fn set_expanded(&self, expanded: bool) {
        if self.is_expanded.get() != expanded {
            self.is_expanded.set(expanded);
            if expanded {
                self.content_box.set_visible(true);
                self.container.add_css_class("expanded");
                debug!("Opponents panel expanded (via control bar)");
            } else {
                self.content_box.set_visible(false);
                self.container.remove_css_class("expanded");
                debug!("Opponents panel collapsed (via control bar)");
            }
            if crate::ui::layer::backend() == crate::ui::layer::Backend::X11 && self.wants_visible.get() {
                if expanded {
                    self.window.present();
                } else {
                    self.window.set_visible(false);
                }
            }
        }
    }

    /// Check if the panel content is expanded.
    pub fn is_expanded(&self) -> bool {
        self.is_expanded.get()
    }
}

impl Default for OpponentListWindow {
    fn default() -> Self {
        Self::new()
    }
}

/// CSS for the opponent list panel.
/// Styled to match the composition guides theme.
pub fn opponent_list_css() -> &'static str {
    r#"
    .opponent-list-window {
        background-color: transparent;
    }

    .opponent-list-panel {
        background-color: transparent;
        border-radius: 8px;
        padding: 0;
        min-width: 0;
    }

    .opponent-list-panel.expanded {
        background-color: rgba(20, 20, 30, 0.95);
        padding: 8px;
        min-width: 180px;
    }

    .opponent-list-content {
        /* Container for header + list that can be hidden */
    }

    .opponent-list-header {
        font-size: 14px;
        font-weight: bold;
        color: #ffffff;
        margin-bottom: 4px;
        padding: 4px 8px;
    }

    .opponent-list {
        /* Container for opponent rows */
    }

    .opponent-row {
        padding: 4px 8px;
        margin: 2px 0;
        border-radius: 4px;
        background-color: rgba(255, 255, 255, 0.03);
    }

    .opponent-row:hover {
        background-color: rgba(255, 255, 255, 0.08);
    }

    .opponent-position {
        font-size: 11px;
        color: #888888;
        font-family: monospace;
    }

    .opponent-name {
        font-size: 12px;
        color: #ffffff;
        font-weight: 500;
    }

    .opponent-eliminated {
        opacity: 0.5;
    }

    .opponent-eliminated .opponent-name {
        text-decoration: line-through;
    }

    .screenshot-indicator {
        font-size: 10px;
        color: #666666;
    }
    "#
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_opponent_info_default() {
        let info = OpponentInfo {
            player_number: 1,
            display_name: "Test Hero".to_string(),
            hero_card_id: Some("BG_TEST_HERO".to_string()),
            has_snapshot: false,
            leaderboard_place: 1,
            is_eliminated: false,
        };
        assert_eq!(info.player_number, 1);
        assert_eq!(info.display_name, "Test Hero");
        assert!(!info.is_eliminated);
    }

    #[test]
    fn test_panel_id() {
        assert_eq!(OPPONENT_LIST_PANEL_ID, "opponent_list");
    }

    #[test]
    fn test_css_generation() {
        let css = opponent_list_css();
        assert!(css.contains(".opponent-list-panel"));
        assert!(css.contains(".opponent-row"));
        assert!(css.contains(".opponent-eliminated"));
    }
}
