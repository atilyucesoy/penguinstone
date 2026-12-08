//! Hero picking panel displaying hero statistics during hero selection.
//!
//! Shows tier ratings, average placement, and pick rates for available
//! hero choices during the Battlegrounds hero selection phase.

use crate::ui::hero_picking_viewmodel::{HeroPickingViewModel, LoadingState};
use crate::ui::panel::Panel;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, CssProvider, Label, Orientation, Widget};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::RwLock;
use std::time::Duration;

/// Panel ID for the hero picking panel.
pub const HERO_PICKING_PANEL_ID: &str = "hero_picking";

/// Update interval for the hero picking panel (in milliseconds).
const UPDATE_INTERVAL_MS: u64 = 250;

/// Panel displaying hero picking statistics.
pub struct HeroPickingPanel {
    container: GtkBox,
    content_box: GtkBox,
    viewmodel: Arc<RwLock<HeroPickingViewModel>>,
    last_update_hash: Cell<u64>,
}

impl HeroPickingPanel {
    /// Create a new hero picking panel.
    pub fn new(viewmodel: Arc<RwLock<HeroPickingViewModel>>) -> Self {
        let container = GtkBox::new(Orientation::Vertical, 0);
        container.add_css_class("panel");
        container.add_css_class("hero-picking-panel");

        // Create content box for hero entries
        let content_box = GtkBox::new(Orientation::Vertical, 4);
        content_box.add_css_class("hero-picking-content");
        container.append(&content_box);

        // Apply custom CSS for the hero picking panel
        Self::apply_css(&container);

        // Initialize with current viewmodel state
        let initial_hash = Self::compute_state_hash(&viewmodel);
        Self::update_content(&content_box, &viewmodel);

        // Set initial visibility based on viewmodel state
        let visible = viewmodel.read().map(|vm| vm.is_visible()).unwrap_or(false);
        container.set_visible(visible);

        // Set up periodic update timer to sync with viewmodel changes
        let content_box_clone = content_box.clone();
        let viewmodel_clone = Arc::clone(&viewmodel);
        let container_weak = container.downgrade();
        let last_hash = Cell::new(initial_hash);

        glib::timeout_add_local(Duration::from_millis(UPDATE_INTERVAL_MS), move || {
            // Check if the widget still exists
            let Some(container) = container_weak.upgrade() else {
                return glib::ControlFlow::Break;
            };

            // Additional check: if container has no parent, it's been removed
            if container.parent().is_none() {
                return glib::ControlFlow::Break;
            }

            // Check if state has changed
            let current_hash = Self::compute_state_hash(&viewmodel_clone);
            if current_hash != last_hash.get() {
                Self::update_content(&content_box_clone, &viewmodel_clone);
                last_hash.set(current_hash);

                // Update visibility
                let visible = viewmodel_clone
                    .read()
                    .map(|vm| vm.is_visible())
                    .unwrap_or(false);
                container.set_visible(visible);
            }

            glib::ControlFlow::Continue
        });

        Self {
            container,
            content_box,
            viewmodel,
            last_update_hash: Cell::new(initial_hash),
        }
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
        let header = Label::new(Some("Hero Stats"));
        header.add_css_class("hero-picking-header");
        content_box.append(&header);

        let loading_label = Label::new(Some("Loading stats..."));
        loading_label.add_css_class("hero-picking-loading");
        content_box.append(&loading_label);
    }

    /// Show error state with message.
    fn show_error_state(content_box: &GtkBox, error_message: Option<&str>) {
        let header = Label::new(Some("Hero Stats"));
        header.add_css_class("hero-picking-header");
        content_box.append(&header);

        let message = error_message.unwrap_or("Stats unavailable");
        let error_label = Label::new(Some(message));
        error_label.add_css_class("hero-picking-error");
        content_box.append(&error_label);
    }

    /// Show hero statistics.
    fn show_hero_stats(content_box: &GtkBox, vm: &HeroPickingViewModel) {
        let header = Label::new(Some("Hero Stats"));
        header.add_css_class("hero-picking-header");
        content_box.append(&header);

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

    /// Apply CSS styling for the hero picking panel.
    fn apply_css(widget: &GtkBox) {
        let css = CssProvider::new();
        css.load_from_string(
            r#"
            .hero-picking-panel {
                background-color: rgba(20, 20, 30, 0.85);
                border-radius: 8px;
                padding: 8px;
                min-width: 320px;
                max-width: 400px;
            }

            .hero-picking-header {
                color: #ffffff;
                font-weight: bold;
                font-size: 14px;
                margin-bottom: 4px;
            }

            .hero-picking-loading {
                color: #aaaaaa;
                font-style: italic;
            }

            .hero-picking-error {
                color: #ff6666;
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
            &widget.display(),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

impl Panel for HeroPickingPanel {
    fn id(&self) -> &str {
        HERO_PICKING_PANEL_ID
    }

    fn widget(&self) -> &Widget {
        self.container.upcast_ref()
    }

    fn update(&self) {
        let current_hash = Self::compute_state_hash(&self.viewmodel);

        // Only update if state changed
        if current_hash != self.last_update_hash.get() {
            Self::update_content(&self.content_box, &self.viewmodel);
            self.last_update_hash.set(current_hash);
        }

        // Update visibility
        let visible = self
            .viewmodel
            .read()
            .map(|vm| vm.is_visible())
            .unwrap_or(false);
        self.container.set_visible(visible);
    }
}
