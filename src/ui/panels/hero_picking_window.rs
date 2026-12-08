//! Hero picking window displaying hero statistics during hero selection.
//!
//! Shows tier ratings, average placement, and pick rates for available
//! hero choices during the Battlegrounds hero selection phase.
//!
//! This is a standalone interactive window (not embedded in the click-through overlay).
//! Visibility is controlled by the control bar's HG/CG toggle buttons.

use crate::ui::hero_picking_viewmodel::{HeroPickingViewModel, LoadingState};
use gdk4;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, CssProvider, Label, Orientation, Window};
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::RwLock;
use std::time::Duration;

/// Update interval for the hero picking panel (in milliseconds).
const UPDATE_INTERVAL_MS: u64 = 250;

/// Standalone window displaying hero picking statistics.
///
/// Uses layer-shell to appear above the game window.
/// Visibility is controlled externally via the control bar toggle buttons.
pub struct HeroPickingWindow {
    /// The main panel window showing full hero stats
    window: Window,
}

impl HeroPickingWindow {
    /// Create a new hero picking window.
    ///
    /// The window starts hidden and should be shown when hero choices are available.
    pub fn new(viewmodel: Arc<RwLock<HeroPickingViewModel>>) -> Self {
        let window = Window::builder()
            .title("Hero Guide")
            .decorated(false)
            .resizable(false)
            .modal(false)
            .default_width(350)
            .default_height(200)
            .build();

        // Initialize layer shell for Wayland overlay support
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("battlegrounds-tracker-hero-picking");

        // Don't reserve exclusive space
        window.set_exclusive_zone(-1);

        // No keyboard focus needed (but mouse/scroll will work)
        window.set_keyboard_mode(KeyboardMode::None);

        // Position on the top-right of the screen (same position as composition guide)
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Right, true);
        window.set_anchor(Edge::Bottom, false);
        window.set_anchor(Edge::Left, false);

        // Margin from edges (right side positioning)
        window.set_margin(Edge::Top, 60);
        window.set_margin(Edge::Right, 20);

        window.add_css_class("hero-picking-window");

        // Main container
        let container = GtkBox::new(Orientation::Vertical, 0);
        container.add_css_class("hero-picking-panel");

        // Header row with title only (no minimize button - controlled by control bar)
        let header_row = GtkBox::new(Orientation::Horizontal, 8);
        header_row.add_css_class("hero-picking-header-row");

        let header = Label::new(Some("Hero Guide"));
        header.add_css_class("hero-picking-header");
        header.set_hexpand(true);
        header.set_xalign(0.0);
        header_row.append(&header);

        container.append(&header_row);

        // Create content box for hero entries (below the fixed header)
        let content_box = GtkBox::new(Orientation::Vertical, 4);
        content_box.add_css_class("hero-picking-content");
        container.append(&content_box);

        window.set_child(Some(&container));

        // Apply custom CSS
        Self::apply_css(&window);

        // Initialize with current viewmodel state
        let initial_hash = Self::compute_state_hash(&viewmodel);
        Self::update_content(&content_box, &viewmodel);

        // Window starts hidden - will be shown when hero choices are available
        window.set_visible(false);

        let last_update_hash = Rc::new(Cell::new(initial_hash));

        // Set up periodic update timer to sync content with viewmodel changes
        let content_box_clone = content_box.clone();
        let viewmodel_clone = Arc::clone(&viewmodel);
        let window_weak = window.downgrade();
        let last_hash_clone = Rc::clone(&last_update_hash);

        glib::timeout_add_local(Duration::from_millis(UPDATE_INTERVAL_MS), move || {
            // Check if the window still exists
            let Some(_win) = window_weak.upgrade() else {
                return glib::ControlFlow::Break;
            };

            // Check if content state has changed (not visibility)
            let current_hash = Self::compute_state_hash(&viewmodel_clone);
            if current_hash != last_hash_clone.get() {
                Self::update_content(&content_box_clone, &viewmodel_clone);
                last_hash_clone.set(current_hash);
            }

            glib::ControlFlow::Continue
        });

        // Note: content_box, viewmodel, and last_update_hash are captured by the
        // timer closure above, which keeps them alive for the window's lifetime.
        Self { window }
    }

    /// Show the hero picking window.
    pub fn show(&self) {
        self.window.set_visible(true);
    }

    /// Hide the hero picking window.
    pub fn hide(&self) {
        self.window.set_visible(false);
    }

    /// Check if the window is visible.
    pub fn is_visible(&self) -> bool {
        self.window.is_visible()
    }

    /// Update position based on Hearthstone window geometry.
    ///
    /// Positions the hero picking panel at the top-right of the game window.
    ///
    /// # Arguments
    /// * `game_x` - X coordinate of the game window
    /// * `game_y` - Y coordinate of the game window
    /// * `game_width` - Width of the game window
    /// * `_game_height` - Height of the game window (unused)
    pub fn update_geometry(&self, game_x: i32, game_y: i32, game_width: u32, _game_height: u32) {
        tracing::debug!(
            "Updating hero picking position for game window at ({}, {}) size {}",
            game_x,
            game_y,
            game_width,
        );

        // Get display - use default display since window may not have a surface yet
        let Some(display) = gdk4::Display::default() else {
            tracing::debug!("No default display available");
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
                    // Position at top-right of the game window
                    let game_right = game_x + game_width as i32;
                    let monitor_right = mon_geom.x() + mon_geom.width();
                    let margin_right = monitor_right - game_right + 20; // 20px inside from right edge
                    let margin_top = game_y - mon_geom.y() + 60; // 60px down from top (below control bar)

                    tracing::debug!(
                        "Setting hero picking to monitor {} with margins (top={}, right={})",
                        i,
                        margin_top,
                        margin_right
                    );

                    // Update main panel window
                    self.window.set_monitor(&monitor);
                    self.window.set_margin(Edge::Top, margin_top);
                    self.window.set_margin(Edge::Right, margin_right);
                    return;
                }
            }
        }

        // Fallback: use absolute margins if we can't find the right monitor
        tracing::debug!("Could not find monitor for game window, using absolute margins");
        self.window.set_margin(Edge::Top, 60);
        self.window.set_margin(Edge::Right, 20);
    }

    /// Compute a simple hash of the viewmodel state for change detection.
    fn compute_state_hash(viewmodel: &Arc<RwLock<HeroPickingViewModel>>) -> u64 {
        let Ok(vm) = viewmodel.read() else {
            return 0;
        };

        // Simple hash based on key state elements
        let mut hash: u64 = 0;
        hash = hash.wrapping_add(vm.choice_count() as u64);
        hash = hash
            .wrapping_mul(31)
            .wrapping_add(vm.loading_state() as u64);
        hash = hash
            .wrapping_mul(31)
            .wrapping_add(if vm.is_visible() { 1 } else { 0 });
        hash = hash
            .wrapping_mul(31)
            .wrapping_add(if vm.has_stats() { 1 } else { 0 });
        hash = hash
            .wrapping_mul(31)
            .wrapping_add(if vm.has_guides() { 1 } else { 0 });
        hash = hash
            .wrapping_mul(31)
            .wrapping_add(if vm.has_error() { 1 } else { 0 });

        // Include stats and guides in hash
        for choice in vm.choices() {
            if let Some(ref stats) = choice.stats {
                hash = hash.wrapping_mul(31).wrapping_add(stats.tier as u64);
                hash = hash
                    .wrapping_mul(31)
                    .wrapping_add((stats.avg_placement * 100.0) as u64);
            }
            if choice.guide.is_some() {
                hash = hash.wrapping_mul(31).wrapping_add(1);
            }
        }

        hash
    }

    /// Update the content box with current viewmodel state.
    fn update_content(content_box: &GtkBox, viewmodel: &Arc<RwLock<HeroPickingViewModel>>) {
        // Clear existing children
        while let Some(child) = content_box.first_child() {
            content_box.remove(&child);
        }

        let Ok(vm) = viewmodel.read() else {
            return;
        };

        match vm.loading_state() {
            LoadingState::Idle => {
                // Nothing to show
            }
            LoadingState::Loading => {
                Self::show_loading_state(content_box);
            }
            LoadingState::Loaded => {
                Self::show_hero_stats(content_box, &vm);
            }
            LoadingState::Error => {
                Self::show_error_state(content_box, vm.error_message());
            }
        }
    }

    /// Show loading state indicator.
    fn show_loading_state(content_box: &GtkBox) {
        let loading_label = Label::new(Some("Loading stats..."));
        loading_label.add_css_class("hero-picking-loading");
        content_box.append(&loading_label);
    }

    /// Show error state with message.
    fn show_error_state(content_box: &GtkBox, error_message: Option<&str>) {
        let message = error_message.unwrap_or("Stats unavailable");
        let error_label = Label::new(Some(message));
        error_label.add_css_class("hero-picking-error");
        content_box.append(&error_label);
    }

    /// Show hero statistics.
    fn show_hero_stats(content_box: &GtkBox, vm: &HeroPickingViewModel) {
        for choice in vm.choices() {
            let row = Self::create_hero_row(choice);
            content_box.append(&row);
        }
    }

    /// Create a row widget for a single hero choice.
    fn create_hero_row(choice: &crate::ui::hero_picking_viewmodel::HeroChoiceDisplay) -> GtkBox {
        let row = GtkBox::new(Orientation::Vertical, 2);
        row.add_css_class("hero-row");

        // Header row with name and stats/indicator
        let header = GtkBox::new(Orientation::Horizontal, 8);
        header.add_css_class("hero-header");

        if let Some(ref stats) = choice.stats {
            // Tier badge
            let tier_label = Label::new(Some(&format!("[{}]", stats.tier_letter())));
            tier_label.add_css_class("hero-tier");
            tier_label.add_css_class(stats.tier_css_class());
            tier_label.set_width_chars(3);
            header.append(&tier_label);

            // Hero name (truncated if needed)
            let name = if choice.name.len() > 12 {
                format!("{}...", &choice.name[..12])
            } else {
                choice.name.clone()
            };
            let name_label = Label::new(Some(&name));
            name_label.add_css_class("hero-name");
            name_label.set_hexpand(true);
            name_label.set_xalign(0.0);
            name_label.set_width_chars(14);
            header.append(&name_label);

            // Average placement
            let avg_label = Label::new(Some(&format!("{} avg", stats.avg_placement_str())));
            avg_label.add_css_class("hero-avg");
            avg_label.set_width_chars(8);
            header.append(&avg_label);
        } else {
            // No tier stats - just show hero name
            let name_label = Label::new(Some(&choice.name));
            name_label.add_css_class("hero-name");
            name_label.set_hexpand(true);
            name_label.set_xalign(0.0);
            header.append(&name_label);

            // Indicator if guide is available
            if choice.guide.is_some() {
                let guide_indicator = Label::new(Some("[Guide]"));
                guide_indicator.add_css_class("hero-guide-indicator");
                header.append(&guide_indicator);
            } else {
                let no_info = Label::new(Some("--"));
                no_info.add_css_class("hero-no-stats");
                header.append(&no_info);
            }
        }

        row.append(&header);

        // Guide text (if available and no stats)
        if choice.stats.is_none()
            && let Some(ref guide) = choice.guide
        {
            let guide_label = Label::new(Some(guide));
            guide_label.add_css_class("hero-guide-text");
            guide_label.set_xalign(0.0);
            guide_label.set_wrap(true);
            guide_label.set_wrap_mode(gtk4::pango::WrapMode::Word);
            guide_label.set_max_width_chars(50);
            row.append(&guide_label);
        }

        row
    }

    /// Apply CSS styling for the hero picking window.
    fn apply_css(window: &Window) {
        let css = CssProvider::new();
        css.load_from_string(
            r#"
            .hero-picking-window {
                background-color: transparent;
            }

            .hero-picking-panel {
                background-color: rgba(20, 20, 30, 0.95);
                border-radius: 8px;
                padding: 8px;
                min-width: 320px;
                max-width: 400px;
            }

            .hero-picking-header-row {
                padding: 4px 8px;
                margin-bottom: 4px;
            }

            .hero-picking-header {
                color: #ffffff;
                font-weight: bold;
                font-size: 14px;
            }

            .hero-picking-content {
                padding: 0 4px;
            }

            .hero-picking-loading {
                color: #aaaaaa;
                font-style: italic;
                padding: 8px;
            }

            .hero-picking-error {
                color: #ff6666;
                padding: 8px;
            }

            .hero-row {
                padding: 2px 4px;
            }

            .hero-tier {
                font-weight: bold;
                font-family: monospace;
            }

            .tier-s {
                color: #ffd700;
            }

            .tier-a {
                color: #44ff44;
            }

            .tier-b {
                color: #4488ff;
            }

            .tier-c {
                color: #ff9944;
            }

            .tier-d {
                color: #ff4444;
            }

            .hero-name {
                color: #ffffff;
            }

            .hero-avg {
                color: #cccccc;
                font-size: 12px;
            }

            .hero-no-stats {
                color: #666666;
            }

            .hero-guide-indicator {
                color: #88ccff;
                font-size: 11px;
            }

            .hero-guide-text {
                color: #aaaaaa;
                font-size: 11px;
                padding-left: 4px;
                margin-top: 2px;
            }

            .hero-header {
                padding: 2px 0;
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
