//! Placing overlay windows relative to the Hearthstone window.
//!
//! Offsets are given at 1080p and scaled with the game window's height,
//! so a panel lands in the same spot at any resolution.

use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::Window;

use crate::services::x11_geometry::WindowGeometry;
use crate::ui::layer::{Edge, OverlayLayer};

/// Where a panel sits on the game window.
#[derive(Debug, Clone, Copy)]
pub enum GameAnchor {
    /// Left/top offsets from the game's top-left corner (1080p units).
    TopLeft { x: f64, y: f64 },
    /// Right/top offsets from the game's top-right corner (1080p units).
    TopRight { right: f64, y: f64 },
}

/// The monitor containing the middle of the game window.
fn monitor_for(window: &Window, game: &WindowGeometry) -> Option<gdk::Monitor> {
    let display = WidgetExt::display(window);
    let monitors = display.monitors();
    let cx = game.x + game.width as i32 / 2;
    let cy = game.y + game.height as i32 / 2;
    (0..monitors.n_items())
        .filter_map(|i| monitors.item(i).and_then(|o| o.downcast::<gdk::Monitor>().ok()))
        .find(|m| {
            let g = m.geometry();
            let s = m.scale_factor().max(1);
            cx >= g.x() * s && cx < (g.x() + g.width()) * s && cy >= g.y() * s && cy < (g.y() + g.height()) * s
        })
}

/// Anchors `window` (already `init_layer_shell`ed, anchored Top and
/// Left/Right to match `anchor`) at `anchor` on the game window.
pub fn place(window: &Window, game: &WindowGeometry, anchor: GameAnchor) {
    let Some(m) = monitor_for(window, game) else { return };
    let g = m.geometry();
    let s = m.scale_factor().max(1);
    let k = game.height as f64 / 1080.0;
    let top = game.y / s - g.y();
    window.set_monitor(&m);
    match anchor {
        GameAnchor::TopLeft { x, y } => {
            window.set_margin(Edge::Left, (game.x / s - g.x() + (x * k) as i32 / s).max(0));
            window.set_margin(Edge::Top, (top + (y * k) as i32 / s).max(0));
        }
        GameAnchor::TopRight { right, y } => {
            let game_right = (game.x + game.width as i32) / s;
            window.set_margin(Edge::Right, (g.x() + g.width() - game_right + (right * k) as i32 / s).max(0));
            window.set_margin(Edge::Top, (top + (y * k) as i32 / s).max(0));
        }
    }
}

/// Re-maps the window so it takes its new content's size (overlay
/// windows don't grow or shrink on their own once mapped).
pub fn refit(window: &Window) {
    window.set_visible(false);
    window.set_default_size(1, 1);
    window.set_visible(true);
}
