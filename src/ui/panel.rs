//! Panel system for organizing UI components in the overlay.
//!
//! Panels are individual UI components (turn counter, stats, etc.) that
//! can be positioned and shown/hidden independently.
//!
//! # Layout
//!
//! The container uses a GTK Overlay with positioned boxes for different
//! screen regions (top-left, top-right, etc.). Panels are added to the
//! appropriate region based on their `PanelPosition`.

use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, Orientation, Overlay, Widget};
use std::collections::HashMap;

/// Position for a panel within the overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelPosition {
    /// Top-left corner of the overlay.
    TopLeft,
    /// Top-right corner of the overlay.
    TopRight,
    /// Bottom-left corner of the overlay.
    BottomLeft,
    /// Bottom-right corner of the overlay.
    BottomRight,
}

/// Trait for overlay panels.
pub trait Panel {
    /// Get the panel's unique identifier.
    fn id(&self) -> &str;

    /// Get the panel's widget for display.
    fn widget(&self) -> &Widget;

    /// Update the panel's display based on current state.
    fn update(&self);

    /// Show the panel.
    fn show(&self) {
        self.widget().set_visible(true);
    }

    /// Hide the panel.
    fn hide(&self) {
        self.widget().set_visible(false);
    }

    /// Check if the panel is currently visible.
    fn is_visible(&self) -> bool {
        self.widget().is_visible()
    }
}

/// Container for managing multiple panels using GTK alignment.
///
/// Uses an Overlay with positioned boxes for each corner region.
/// Panels are added to the appropriate region and stack vertically.
pub struct PanelContainer {
    container: Overlay,
    /// Boxes for each position region.
    regions: HashMap<PanelPosition, GtkBox>,
    panels: HashMap<String, Box<dyn Panel>>,
}

impl PanelContainer {
    /// Create a new panel container.
    pub fn new() -> Self {
        let container = Overlay::new();
        container.set_hexpand(true);
        container.set_vexpand(true);

        // Create an empty child to allow the overlay to expand
        let empty = GtkBox::new(Orientation::Vertical, 0);
        empty.set_hexpand(true);
        empty.set_vexpand(true);
        container.set_child(Some(&empty));

        let mut regions = HashMap::new();

        // Create region boxes for each corner
        for position in [
            PanelPosition::TopLeft,
            PanelPosition::TopRight,
            PanelPosition::BottomLeft,
            PanelPosition::BottomRight,
        ] {
            let region_box = GtkBox::new(Orientation::Vertical, 8);
            region_box.set_margin_top(10);
            region_box.set_margin_bottom(10);
            region_box.set_margin_start(10);
            region_box.set_margin_end(10);

            // Set alignment based on position
            match position {
                PanelPosition::TopLeft => {
                    region_box.set_halign(Align::Start);
                    region_box.set_valign(Align::Start);
                }
                PanelPosition::TopRight => {
                    region_box.set_halign(Align::End);
                    region_box.set_valign(Align::Start);
                }
                PanelPosition::BottomLeft => {
                    region_box.set_halign(Align::Start);
                    region_box.set_valign(Align::End);
                }
                PanelPosition::BottomRight => {
                    region_box.set_halign(Align::End);
                    region_box.set_valign(Align::End);
                }
            }

            container.add_overlay(&region_box);
            regions.insert(position, region_box);
        }

        Self {
            container,
            regions,
            panels: HashMap::new(),
        }
    }

    /// Get the container widget.
    pub fn widget(&self) -> &Overlay {
        &self.container
    }

    /// Register a panel at a specific position.
    pub fn register<P: Panel + 'static>(&mut self, panel: P, position: PanelPosition) {
        let id = panel.id().to_string();

        if let Some(region) = self.regions.get(&position) {
            region.append(panel.widget());
        }

        self.panels.insert(id, Box::new(panel));
    }

    /// Get a panel by ID.
    pub fn get(&self, id: &str) -> Option<&dyn Panel> {
        self.panels.get(id).map(|p| p.as_ref())
    }

    /// Show a panel by ID.
    pub fn show_panel(&self, id: &str) {
        if let Some(panel) = self.panels.get(id) {
            panel.show();
        }
    }

    /// Hide a panel by ID.
    pub fn hide_panel(&self, id: &str) {
        if let Some(panel) = self.panels.get(id) {
            panel.hide();
        }
    }

    /// Update all panels.
    pub fn update_all(&self) {
        for panel in self.panels.values() {
            panel.update();
        }
    }
}

impl Default for PanelContainer {
    fn default() -> Self {
        Self::new()
    }
}
