//! Small badge shown to the left of a hovered opponent portrait with the
//! player's name and Battlegrounds MMR (from the 8000+ leaderboard).

use gtk4::gdk;
use gtk4::prelude::*;
use gtk4::{CssProvider, Label, Window};

use crate::services::mmr::{BadgeKind, MmrEvent};
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};

const GAP: i32 = 14;

/// The hover badge window.
pub struct MmrBadge {
    window: Window,
    label: Label,
}

impl MmrBadge {
    pub fn new() -> Self {
        let window = Window::builder()
            .title("Battlegrounds MMR")
            .decorated(false)
            .resizable(false)
            .build();
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("battlegrounds-tracker-mmr");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Right, true);
        window.set_anchor(Edge::Bottom, false);
        window.set_anchor(Edge::Left, false);
        window.add_css_class("mmr-badge-window");

        let label = Label::new(None);
        label.add_css_class("mmr-badge");
        // X11 windows here can't show transparent corners (they turn black).
        if crate::ui::layer::backend() == crate::ui::layer::Backend::X11 {
            label.add_css_class("square");
        }
        window.set_child(Some(&label));

        let css = CssProvider::new();
        css.load_from_string(
            r#"
            window.mmr-badge-window { background-color: transparent; }
            .mmr-badge {
                padding: 6px 12px;
                border-radius: 9px;
                font-size: 14.5pt;
                font-weight: bold;
                color: #f2eadc;
                background-color: rgba(22, 18, 14, 0.94);
                border: 1px solid rgba(148, 122, 82, 0.56);
                font-feature-settings: "tnum" 1;
            }
            .mmr-badge.rated { border-color: #e5bc5b; color: #e5bc5b; }
            .mmr-badge.unrated { color: #cfc3af; border-color: rgba(148, 122, 82, 0.42); }
            .mmr-badge.square { border-radius: 0; }
            .mmr-badge.info { color: #7db4cf; border-color: rgba(125, 180, 207, 0.52); font-size: 11pt; }
            "#,
        );
        gtk4::style_context_add_provider_for_display(
            &WidgetExt::display(&window),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        // Clicks pass through to the game (except in layout mode).
        crate::ui::layer::set_click_through(&window, true);

        Self { window, label }
    }

    /// Applies an event from the MMR service.
    pub fn handle(&self, ev: &MmrEvent) {
        match ev {
            MmrEvent::Hide => self.window.set_visible(false),
            MmrEvent::Show { anchor_x, anchor_y, text, kind, .. } => {
                self.label.set_text(text);
                for c in ["rated", "unrated", "info"] {
                    self.label.remove_css_class(c);
                }
                self.label.add_css_class(match kind {
                    BadgeKind::Rated => "rated",
                    BadgeKind::Unrated => "unrated",
                    BadgeKind::Info => "info",
                });
                self.place(*anchor_x, *anchor_y);
                // Re-map so the window takes the new text's size.
                self.window.set_visible(false);
                self.window.set_default_size(1, 1);
                self.window.set_visible(true);
            }
        }
    }

    /// Right edge of the badge `GAP` px left of the portrait, vertically
    /// centered on it (approximately: half the badge's natural height).
    fn place(&self, ax: i32, ay: i32) {
        let display = WidgetExt::display(&self.window);
        let monitors = display.monitors();
        let mut chosen: Option<gdk::Monitor> = None;
        for i in 0..monitors.n_items() {
            if let Some(m) = monitors.item(i).and_then(|o| o.downcast::<gdk::Monitor>().ok()) {
                let g = m.geometry();
                let s = m.scale_factor().max(1);
                let (gx, gy, gw, gh) = (g.x() * s, g.y() * s, g.width() * s, g.height() * s);
                if ax >= gx && ax < gx + gw && ay >= gy && ay < gy + gh {
                    chosen = Some(m);
                    break;
                }
            }
        }
        let Some(m) = chosen else { return };
        let g = m.geometry();
        let s = m.scale_factor().max(1);
        let (_, nat_h, _, _) = self.label.measure(gtk4::Orientation::Vertical, -1);
        let right = g.x() + g.width() - (ax / s - GAP);
        let top = (ay / s - g.y() - nat_h / 2).max(0);
        self.window.set_monitor(&m);
        self.window.set_margin(Edge::Right, right);
        self.window.set_margin(Edge::Top, top);
    }
}

impl Default for MmrBadge {
    fn default() -> Self {
        Self::new()
    }
}
