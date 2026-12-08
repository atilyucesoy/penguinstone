//! Overlay window implementation using gtk4-layer-shell for Wayland.
//!
//! Creates a transparent, click-through overlay window that displays
//! on top of the game without capturing input.
//!
//! # Visibility Strategy
//!
//! Due to known issues with gtk4-layer-shell where `set_visible()` can cause
//! segfaults and surface mapping issues after multiple show/hide cycles
//! (see: https://github.com/wmww/gtk4-layer-shell/issues/23),
//! we use a **destroy and recreate** strategy instead of toggling visibility.
//!
//! When hiding: The window is destroyed via `close()`
//! When showing: A new window is created from scratch
//!
//! This approach is more reliable on Wayland and avoids the problematic
//! GTK surface state management.
//!
//! # Geometry-Based Positioning
//!
//! The overlay can be positioned to match a specific window (e.g., Hearthstone)
//! by providing geometry coordinates. When geometry is provided, the overlay
//! uses margins to position itself instead of anchoring to all edges.

use gdk4::prelude::SurfaceExt;
use gtk4::prelude::*;
use gtk4::{ApplicationWindow, CssProvider};
use crate::ui::layer::{Edge, Layer, OverlayLayer};
use std::cell::RefCell;
use std::rc::Rc;

use crate::services::x11_geometry::WindowGeometry;

/// Manages overlay window lifecycle with destroy/recreate strategy.
///
/// This manager handles the complexities of showing/hiding gtk4-layer-shell
/// windows reliably by destroying and recreating them rather than toggling
/// visibility, which has known issues with Wayland surfaces.
pub struct OverlayManager {
    app: gtk4::Application,
    inner: Rc<RefCell<OverlayManagerInner>>,
}

struct OverlayManagerInner {
    window: Option<ApplicationWindow>,
    child_builder: Option<Box<dyn Fn() -> gtk4::Widget>>,
    is_wayland: bool,
    /// Current geometry for positioned mode, None for full-screen mode.
    geometry: Option<WindowGeometry>,
}

impl OverlayManager {
    /// Create a new overlay manager for the given application.
    ///
    /// Returns `None` if not running on a Wayland session.
    pub fn new(app: &gtk4::Application) -> Option<Self> {
        if !Self::is_wayland_session() && std::env::var_os("DISPLAY").is_none() {
            tracing::warn!("Not running on Wayland - overlay requires Wayland session");
            return None;
        }

        Some(Self {
            app: app.clone(),
            inner: Rc::new(RefCell::new(OverlayManagerInner {
                window: None,
                child_builder: None,
                is_wayland: true,
                geometry: None,
            })),
        })
    }

    /// Check if running on a Wayland session.
    fn is_wayland_session() -> bool {
        std::env::var("WAYLAND_DISPLAY").is_ok()
            || std::env::var("XDG_SESSION_TYPE")
                .map(|s| s == "wayland")
                .unwrap_or(false)
    }

    /// Set a builder function that creates the child widget.
    ///
    /// This builder is called each time the overlay is shown to create
    /// a fresh widget tree. The builder should return the root widget
    /// to display in the overlay.
    pub fn set_child_builder<F>(&self, builder: F)
    where
        F: Fn() -> gtk4::Widget + 'static,
    {
        let mut inner = self.inner.borrow_mut();
        inner.child_builder = Some(Box::new(builder));
    }

    /// Show the overlay window.
    ///
    /// If the window doesn't exist, creates a new one using the stored geometry.
    /// If it already exists, this is a no-op.
    ///
    /// Note: Call `update_geometry()` before `show()` to set the position.
    pub fn show(&self) {
        let geometry = self.inner.borrow().geometry;
        self.show_with_geometry(geometry);
    }

    /// Show the overlay window with specific geometry.
    ///
    /// If geometry is provided, the overlay will be positioned and sized
    /// to match. If None, falls back to full-screen mode.
    ///
    /// Note: This overwrites any previously stored geometry.
    pub fn show_with_geometry(&self, geometry: Option<WindowGeometry>) {
        let mut inner = self.inner.borrow_mut();

        if !inner.is_wayland {
            tracing::debug!("Not on Wayland, skipping overlay show");
            return;
        }

        if inner.window.is_some() {
            tracing::debug!("Overlay already visible");
            return;
        }

        inner.geometry = geometry;

        // The full-size overlay is an empty, transparent sheet (all panels
        // are their own windows). Under X11 a game-sized override-redirect
        // window only risks covering the game, so don't create it there.
        if crate::ui::layer::backend() == crate::ui::layer::Backend::X11 {
            tracing::debug!("X11 overlay mode: skipping empty full-size overlay window");
            return;
        }

        tracing::info!("Creating new overlay window (geometry: {:?})", geometry);

        let window = Self::create_layer_shell_window(&self.app, geometry);

        // Set child if builder is configured
        if let Some(ref builder) = inner.child_builder {
            let child = builder();
            window.set_child(Some(&child));
        }

        window.present();
        inner.window = Some(window);

        if let Some(geom) = geometry {
            tracing::debug!(
                "Overlay window created at x={}, y={}, {}x{}",
                geom.x,
                geom.y,
                geom.width,
                geom.height
            );
        } else {
            tracing::debug!("Overlay window created in full-screen mode");
        }
    }

    /// Hide the overlay window.
    ///
    /// Destroys the window completely. A new window will be created
    /// on the next `show()` call.
    pub fn hide(&self) {
        let mut inner = self.inner.borrow_mut();

        if let Some(window) = inner.window.take() {
            tracing::info!("Destroying overlay window");
            window.close();
            tracing::debug!("Overlay window destroyed");
        } else {
            tracing::debug!("Overlay already hidden");
        }
    }

    /// Check if the overlay is currently visible.
    pub fn is_visible(&self) -> bool {
        self.inner.borrow().window.is_some()
    }

    /// Update the overlay geometry.
    ///
    /// If the overlay is visible, it will be repositioned to match the new geometry.
    /// If geometry is None, switches to full-screen mode.
    ///
    /// Note: Due to gtk4-layer-shell limitations, changing geometry requires
    /// recreating the window if the positioning mode changes significantly.
    pub fn update_geometry(&self, geometry: Option<WindowGeometry>) {
        let mut inner = self.inner.borrow_mut();

        // Check if geometry actually changed
        if inner.geometry == geometry {
            tracing::trace!("Geometry unchanged, skipping update");
            return;
        }

        let old_geometry = inner.geometry;
        inner.geometry = geometry;

        // If window exists, update it; otherwise just store for next show()
        if let Some(ref window) = inner.window {
            match (old_geometry, geometry) {
                // Both have geometry - can update margins in place
                (Some(_), Some(geom)) => {
                    Self::apply_geometry_to_window(window, geom);
                    tracing::debug!(
                        "Updated overlay geometry to x={}, y={}, {}x{}",
                        geom.x,
                        geom.y,
                        geom.width,
                        geom.height
                    );
                }
                // Switching from full-screen to positioned - need to recreate window
                (None, Some(_)) => {
                    tracing::info!(
                        "Overlay mode change (full-screen -> positioned). Recreating window."
                    );
                    // Drop the mutable borrow before calling recreate
                    drop(inner);
                    self.recreate_with_current_geometry();
                }
                // Switching from positioned to full-screen - need to recreate window
                (Some(_), None) => {
                    tracing::info!(
                        "Overlay mode change (positioned -> full-screen). Recreating window."
                    );
                    // Drop the mutable borrow before calling recreate
                    drop(inner);
                    self.recreate_with_current_geometry();
                }
                // Both None - no change needed
                (None, None) => {}
            }
        }
    }

    /// Get the current geometry, if set.
    pub fn geometry(&self) -> Option<WindowGeometry> {
        self.inner.borrow().geometry
    }

    /// Recreate the overlay window with the current geometry.
    ///
    /// This is needed when switching between full-screen and positioned modes
    /// because gtk4-layer-shell anchors cannot be changed after window creation.
    fn recreate_with_current_geometry(&self) {
        let mut inner = self.inner.borrow_mut();

        // Close existing window if any
        if let Some(window) = inner.window.take() {
            tracing::debug!("Closing existing window for recreation");
            window.close();
        }

        let geometry = inner.geometry;

        tracing::info!("Recreating overlay window with geometry: {:?}", geometry);

        // Create new window with current geometry
        let window = Self::create_layer_shell_window(&self.app, geometry);

        // Re-add child widget if builder is configured
        if let Some(ref builder) = inner.child_builder {
            let child = builder();
            window.set_child(Some(&child));
        }

        window.present();
        inner.window = Some(window);

        if let Some(geom) = geometry {
            tracing::debug!(
                "Overlay recreated at x={}, y={}, {}x{}",
                geom.x,
                geom.y,
                geom.width,
                geom.height
            );
        } else {
            tracing::debug!("Overlay recreated in full-screen mode");
        }
    }

    /// Apply geometry to an existing window by updating margins.
    fn apply_geometry_to_window(window: &ApplicationWindow, geometry: WindowGeometry) {
        // Transform coordinates to be relative to the window's monitor
        let (monitor, rel_x, rel_y) = Self::find_monitor_for_geometry(geometry);

        // Update monitor if found
        if let Some(mon) = monitor {
            window.set_monitor(&mon);
        }

        // Set margins relative to the monitor
        window.set_margin(Edge::Left, rel_x);
        window.set_margin(Edge::Top, rel_y);

        // Set fixed size
        window.set_default_size(geometry.width as i32, geometry.height as i32);
    }

    /// Find the GDK monitor that contains the given geometry and return
    /// coordinates relative to that monitor.
    ///
    /// X11 coordinates are absolute across the entire virtual screen (all monitors).
    /// Wayland layer-shell margins are relative to the specific output (monitor).
    /// This function transforms absolute X11 coords to monitor-relative coords.
    ///
    /// Returns (Option<Monitor>, relative_x, relative_y).
    /// If no monitor is found, returns the original coordinates unchanged.
    fn find_monitor_for_geometry(geometry: WindowGeometry) -> (Option<gdk4::Monitor>, i32, i32) {
        let display = match gdk4::Display::default() {
            Some(d) => d,
            None => {
                tracing::warn!("No default display, using original coordinates");
                return (None, geometry.x, geometry.y);
            }
        };

        let monitors = display.monitors();
        let n_monitors = monitors.n_items();

        tracing::debug!(
            "Searching {} monitors for geometry at ({}, {})",
            n_monitors,
            geometry.x,
            geometry.y
        );

        // Find the monitor that contains the window's top-left corner
        for i in 0..n_monitors {
            if let Some(item) = monitors.item(i)
                && let Ok(monitor) = item.downcast::<gdk4::Monitor>()
            {
                let mon_geom = monitor.geometry();

                tracing::trace!(
                    "Monitor {}: x={}, y={}, w={}, h={}",
                    i,
                    mon_geom.x(),
                    mon_geom.y(),
                    mon_geom.width(),
                    mon_geom.height()
                );

                // Check if the window's top-left corner is within this monitor
                let in_x =
                    geometry.x >= mon_geom.x() && geometry.x < mon_geom.x() + mon_geom.width();
                let in_y =
                    geometry.y >= mon_geom.y() && geometry.y < mon_geom.y() + mon_geom.height();

                if in_x && in_y {
                    // Found the monitor! Calculate relative coordinates
                    let rel_x = geometry.x - mon_geom.x();
                    let rel_y = geometry.y - mon_geom.y();

                    tracing::info!(
                        "Window on monitor {} ({}x{} at {},{}). Coords: ({},{}) -> ({},{})",
                        i,
                        mon_geom.width(),
                        mon_geom.height(),
                        mon_geom.x(),
                        mon_geom.y(),
                        geometry.x,
                        geometry.y,
                        rel_x,
                        rel_y
                    );

                    return (Some(monitor), rel_x, rel_y);
                }
            }
        }

        tracing::warn!(
            "No monitor found containing ({}, {}), using original coordinates",
            geometry.x,
            geometry.y
        );
        (None, geometry.x, geometry.y)
    }

    /// Create a new layer-shell window with all the proper configuration.
    fn create_layer_shell_window(
        app: &gtk4::Application,
        geometry: Option<WindowGeometry>,
    ) -> ApplicationWindow {
        let window = ApplicationWindow::builder()
            .application(app)
            .title("Battlegrounds Tracker Overlay")
            .decorated(false)
            .build();

        // Initialize layer shell
        window.init_layer_shell();

        // Set layer to overlay (on top of everything)
        window.set_layer(Layer::Overlay);

        // Don't reserve any exclusive space
        window.set_exclusive_zone(-1);

        // Enable keyboard interactivity: None means no keyboard focus
        window.set_keyboard_mode(crate::ui::layer::KeyboardMode::None);

        // Configure positioning based on geometry
        if let Some(geom) = geometry {
            // Find the monitor that contains this geometry and transform coordinates
            let (monitor, rel_x, rel_y) = Self::find_monitor_for_geometry(geom);

            if let Some(mon) = monitor {
                // Set the overlay to appear on the specific monitor
                window.set_monitor(&mon);
                tracing::debug!("Overlay assigned to monitor: {:?}", mon.geometry());
            }

            // Positioned mode: anchor to top-left and use margins
            window.set_anchor(Edge::Top, true);
            window.set_anchor(Edge::Left, true);
            window.set_anchor(Edge::Bottom, false);
            window.set_anchor(Edge::Right, false);

            // Set margins relative to the monitor (not absolute screen coordinates)
            window.set_margin(Edge::Left, rel_x);
            window.set_margin(Edge::Top, rel_y);

            // Set fixed size
            window.set_default_size(geom.width as i32, geom.height as i32);

            tracing::debug!(
                "Overlay positioned at ({}, {}) size {}x{}",
                geom.x,
                geom.y,
                geom.width,
                geom.height
            );
        } else {
            // Full-screen mode: anchor to all edges
            window.set_anchor(Edge::Top, true);
            window.set_anchor(Edge::Bottom, true);
            window.set_anchor(Edge::Left, true);
            window.set_anchor(Edge::Right, true);

            tracing::debug!("Overlay in full-screen mode");
        }

        // Apply transparent CSS
        Self::apply_transparent_style(&window);

        // Set up click-through behavior after window is realized
        window.connect_realize(|win| {
            Self::make_click_through(win);
        });

        window
    }

    /// Make the window click-through by setting an empty input region.
    fn make_click_through(window: &ApplicationWindow) {
        if let Some(surface) = window.surface() {
            let empty_region = cairo::Region::create();
            surface.set_input_region(&empty_region);
            tracing::debug!("Set empty input region for click-through");
        } else {
            tracing::warn!("Could not get surface for click-through setup");
        }
    }

    /// Apply CSS for transparent background.
    fn apply_transparent_style(window: &ApplicationWindow) {
        let css = CssProvider::new();
        css.load_from_string(
            r"
            window {
                background-color: transparent;
            }
            ",
        );

        gtk4::style_context_add_provider_for_display(
            &WidgetExt::display(window),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

// Legacy OverlayWindow struct for backwards compatibility during transition
// TODO: Remove this once main.rs is fully migrated to OverlayManager

/// Transparent overlay window for displaying panels on top of the game.
///
/// **DEPRECATED**: Use `OverlayManager` instead for reliable show/hide behavior.
pub struct OverlayWindow {
    window: ApplicationWindow,
}

impl OverlayWindow {
    /// Create a new overlay window for the given application.
    ///
    /// Returns `None` if not running on a Wayland session.
    pub fn new(app: &gtk4::Application) -> Option<Self> {
        // Check for Wayland session
        if !Self::is_wayland_session() && std::env::var_os("DISPLAY").is_none() {
            tracing::warn!("Not running on Wayland - overlay requires Wayland session");
            return None;
        }

        let window = ApplicationWindow::builder()
            .application(app)
            .title("Battlegrounds Tracker Overlay")
            .decorated(false)
            .build();

        // Initialize layer shell
        window.init_layer_shell();

        // Set layer to overlay (on top of everything)
        window.set_layer(Layer::Overlay);

        // Anchor to all edges to cover the full screen
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Bottom, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Right, true);

        // Don't reserve any exclusive space
        window.set_exclusive_zone(-1);

        // Enable keyboard interactivity: None means no keyboard focus
        window.set_keyboard_mode(crate::ui::layer::KeyboardMode::None);

        // Apply transparent CSS
        Self::apply_transparent_style(&window);

        // Set up click-through behavior after window is realized
        // We need to set an empty input region so clicks pass through
        window.connect_realize(|win| {
            Self::make_click_through(win);
        });

        Some(Self { window })
    }

    /// Check if running on a Wayland session.
    fn is_wayland_session() -> bool {
        std::env::var("WAYLAND_DISPLAY").is_ok()
            || std::env::var("XDG_SESSION_TYPE")
                .map(|s| s == "wayland")
                .unwrap_or(false)
    }

    /// Make the window click-through by setting an empty input region.
    ///
    /// This must be called after the window is realized so we have access
    /// to the underlying GDK surface.
    fn make_click_through(window: &ApplicationWindow) {
        if let Some(surface) = window.surface() {
            // Create an empty region - no area will receive input
            let empty_region = cairo::Region::create();
            surface.set_input_region(&empty_region);
            tracing::debug!("Set empty input region for click-through");
        } else {
            tracing::warn!("Could not get surface for click-through setup");
        }
    }

    /// Apply CSS for transparent background.
    fn apply_transparent_style(window: &ApplicationWindow) {
        let css = CssProvider::new();
        css.load_from_string(
            r"
            window {
                background-color: transparent;
            }
            ",
        );

        gtk4::style_context_add_provider_for_display(
            &WidgetExt::display(window),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    /// Get a reference to the underlying window.
    pub fn window(&self) -> &ApplicationWindow {
        &self.window
    }

    /// Show the overlay window.
    pub fn show(&self) {
        self.window.present();
    }

    /// Hide the overlay window.
    pub fn hide(&self) {
        self.window.set_visible(false);
    }

    /// Set the child widget for the overlay.
    pub fn set_child(&self, child: Option<&impl IsA<gtk4::Widget>>) {
        self.window.set_child(child);
    }
}
