//! Minimalistic Battlegrounds combat odds panel.
//!
//! Styled in PenguinStone's earthly Hearthstone cedar/parchment/sage palette:
//! - Clean header ("Odds") without clutter or "vs Hero" text
//! - Crisp inline Win / Tie / Loss numbers + slim proportional color bar (no chunky boxes)
//! - Single-window `zoom::wrap_collapsible` (`─` → `+`) anchored Top-Right so dragging
//!   and minimizing always stays pinned right in place.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use gdk4;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, CssProvider, DrawingArea, Label, Orientation, Window};

use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use crate::ui::odds_viewmodel::{OddsDisplayState, OddsViewModel};

/// Panel ID for the odds panel.
pub const ODDS_PANEL_ID: &str = "odds";

const UPDATE_INTERVAL_MS: u64 = 250;
const BOTTOM_OFFSET_PX: i32 = 180;
const GAME_MARGIN_RIGHT_PX: i32 = 20;
const ODDS_CONTENT_WIDTH_PX: i32 = 196;
const BAR_HEIGHT_PX: i32 = 6;

/// Render a percentage: show exact `100%` / `0%` when all simulations agree,
/// and cap non-exact extremes (`99.0..99.95` -> `>99%`, `0.05..1.0` -> `<1%`).
#[must_use]
pub fn format_pct(pct: f64) -> String {
    if pct >= 99.95 {
        "100%".to_string()
    } else if pct >= 99.0 {
        ">99%".to_string()
    } else if pct <= 0.05 {
        "0%".to_string()
    } else if pct <= 1.0 {
        "<1%".to_string()
    } else {
        format!("{pct:.1}%")
    }
}

fn rgba(hex: &str) -> gdk4::RGBA {
    let channel = |r: std::ops::Range<usize>| {
        hex.get(r)
            .and_then(|s| u8::from_str_radix(s, 16).ok())
            .unwrap_or(0)
    };
    gdk4::RGBA::new(
        f32::from(channel(1..3)) / 255.0,
        f32::from(channel(3..5)) / 255.0,
        f32::from(channel(5..7)) / 255.0,
        1.0,
    )
}

fn draw_proportional_bar(
    ctx: &cairo::Context,
    width: i32,
    height: i32,
    segments: &[(f64, gdk4::RGBA)],
) {
    use cairo::Operator;

    let width = i32::max(width, 0) as f64;
    let height = i32::max(height, 0) as f64;
    let total: f64 = segments.iter().map(|(pct, _)| *pct).sum();
    let scale = if total > 0.0 { 100.0 / total } else { 0.0 };

    let _ = ctx.save();
    ctx.set_operator(Operator::Clear);
    ctx.rectangle(0.0, 0.0, width, height);
    let _ = ctx.fill();
    let _ = ctx.restore();

    ctx.set_source_rgba(0.11, 0.09, 0.07, 0.95);
    ctx.rectangle(0.0, 0.0, width, height);
    let _ = ctx.fill();

    let mut offset = 0.0_f64;
    for (pct, rgba_color) in segments {
        let seg_w = (pct.max(0.0) * scale) / 100.0 * width;
        let seg_w = if offset + seg_w > width {
            width - offset
        } else {
            seg_w
        };
        if seg_w > 0.0 {
            ctx.set_source_rgba(
                f64::from(rgba_color.red()),
                f64::from(rgba_color.green()),
                f64::from(rgba_color.blue()),
                1.0,
            );
            ctx.rectangle(offset, 0.0, seg_w, height);
            let _ = ctx.fill();
            offset += seg_w;
        }
    }
}

/// Standalone interactive combat odds overlay window.
pub struct OddsPanelWindow {
    window: Window,
}

impl OddsPanelWindow {
    /// Create a new combat odds window (starts hidden).
    pub fn new(viewmodel: Arc<RwLock<OddsViewModel>>) -> Self {
        let window = Window::builder()
            .title("Combat Odds")
            .decorated(false)
            .resizable(false)
            .modal(false)
            .build();

        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("battlegrounds-tracker-odds");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);

        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Right, true);
        window.set_anchor(Edge::Bottom, false);
        window.set_anchor(Edge::Left, false);
        window.set_margin(Edge::Top, 840);
        window.set_margin(Edge::Right, GAME_MARGIN_RIGHT_PX);
        window.add_css_class("odds-panel-window");

        let panel = GtkBox::new(Orientation::Vertical, 5);
        panel.add_css_class("odds-panel");

        let (root, min_btn) = crate::ui::zoom::wrap_collapsible(&window, &panel);

        let header_row = GtkBox::new(Orientation::Horizontal, 6);
        header_row.add_css_class("odds-header-row");

        let header = Label::new(Some("Odds"));
        header.add_css_class("odds-header");
        header.set_hexpand(true);
        header.set_xalign(0.0);
        header_row.append(&header);
        header_row.append(&min_btn);
        panel.append(&header_row);

        let content = GtkBox::new(Orientation::Vertical, 5);
        content.add_css_class("odds-content");
        content.set_size_request(ODDS_CONTENT_WIDTH_PX, -1);
        panel.append(&content);

        window.set_child(Some(&root));
        Self::apply_css(&window);
        window.set_visible(false);

        let vm_clone = Arc::clone(&viewmodel);
        let window_weak = window.downgrade();
        let panel_clone = panel.clone();
        let content_clone = content.clone();
        let last_hash = Rc::new(Cell::new(
            viewmodel.read().map(|vm| vm.state_hash()).unwrap_or(0),
        ));

        glib::timeout_add_local(Duration::from_millis(UPDATE_INTERVAL_MS), move || {
            let Some(win) = window_weak.upgrade() else {
                return glib::ControlFlow::Break;
            };

            let current_hash = vm_clone.read().map(|vm| vm.state_hash()).unwrap_or(0);
            if current_hash != last_hash.get() {
                last_hash.set(current_hash);
                let should_show = vm_clone
                    .read()
                    .map(|vm| vm.should_show_panel() || vm.should_show_restore_button())
                    .unwrap_or(false);
                if win.is_visible() != should_show {
                    win.set_visible(should_show);
                }
                Self::update_content(&panel_clone, &content_clone, &vm_clone);
            }
            glib::ControlFlow::Continue
        });

        Self { window }
    }

    pub fn show(&self) {
        self.window.set_visible(true);
    }

    pub fn hide(&self) {
        self.window.set_visible(false);
    }

    pub fn is_visible(&self) -> bool {
        self.window.is_visible()
    }

    pub fn update_geometry(&self, game_x: i32, game_y: i32, game_width: u32, game_height: u32) {
        let Some(display) = gdk4::Display::default() else {
            return;
        };
        let monitors = display.monitors();

        for i in 0..monitors.n_items() {
            if let Some(item) = monitors.item(i)
                && let Ok(monitor) = item.downcast::<gdk4::Monitor>()
            {
                let mon_geom = monitor.geometry();
                if game_x >= mon_geom.x()
                    && game_x < mon_geom.x() + mon_geom.width()
                    && game_y >= mon_geom.y()
                    && game_y < mon_geom.y() + mon_geom.height()
                {
                    let game_right = game_x + game_width as i32;
                    let monitor_right = mon_geom.x() + mon_geom.width();
                    let margin_right =
                        monitor_right.saturating_sub(game_right) + GAME_MARGIN_RIGHT_PX;
                    let margin_top = (game_y - mon_geom.y() + game_height as i32
                        - BOTTOM_OFFSET_PX)
                        .max(20);

                    self.window.set_monitor(&monitor);
                    self.window.set_margin(Edge::Top, margin_top);
                    self.window.set_margin(Edge::Right, margin_right);
                    return;
                }
            }
        }

        self.window.set_margin(Edge::Top, 840);
        self.window.set_margin(Edge::Right, GAME_MARGIN_RIGHT_PX);
    }

    fn update_content(panel: &GtkBox, content: &GtkBox, viewmodel: &Arc<RwLock<OddsViewModel>>) {
        while let Some(child) = content.first_child() {
            content.remove(&child);
        }

        let Ok(vm) = viewmodel.read() else {
            return;
        };

        panel.remove_css_class("odds-dimmed");
        if vm.is_stale() {
            panel.add_css_class("odds-dimmed");
        }

        match vm.display_state() {
            OddsDisplayState::Idle => {
                let label = Label::new(Some("Waiting for combat…"));
                label.add_css_class("odds-idle");
                label.set_xalign(0.0);
                content.append(&label);
            }
            OddsDisplayState::Pending => {
                let label = Label::new(Some("Simulating…"));
                label.add_css_class("odds-pending");
                label.set_xalign(0.0);
                content.append(&label);
            }
            OddsDisplayState::Hidden => {}
            OddsDisplayState::SetupError(message) => {
                let label = Label::new(Some(message));
                label.add_css_class("odds-setup-error");
                label.set_wrap(true);
                label.set_wrap_mode(gtk4::pango::WrapMode::Word);
                label.set_xalign(0.0);
                label.set_max_width_chars(32);
                content.append(&label);
            }
            OddsDisplayState::Result => Self::show_result(content, &vm),
        }
    }

    fn show_result(content: &GtkBox, vm: &OddsViewModel) {
        let (Some(win), Some(tie), Some(loss)) = (vm.win_pct(), vm.tie_pct(), vm.loss_pct()) else {
            return;
        };

        // Clean inline numbers without bulky boxes
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.set_homogeneous(true);
        row.add_css_class("odds-numbers-row");

        for (text, css) in [
            (format!("W {}", format_pct(win)), "odds-win"),
            (format!("T {}", format_pct(tie)), "odds-tie"),
            (format!("L {}", format_pct(loss)), "odds-loss"),
        ] {
            let lbl = Label::new(Some(&text));
            lbl.add_css_class("odds-number");
            lbl.add_css_class(css);
            lbl.set_xalign(0.5);
            row.append(&lbl);
        }
        content.append(&row);

        let segments: Vec<(f64, gdk4::RGBA)> = vec![
            (win, rgba("#78c27a")),
            (tie, rgba("#e3b857")),
            (loss, rgba("#de7366")),
        ];
        let bar = DrawingArea::new();
        bar.add_css_class("odds-bar");
        bar.set_content_height(BAR_HEIGHT_PX);
        bar.set_hexpand(true);
        bar.set_draw_func(move |_, ctx, width, height| {
            draw_proportional_bar(ctx, width, height, &segments);
        });
        content.append(&bar);
    }

    fn apply_css(window: &Window) {
        let provider = CssProvider::new();
        provider.load_from_string(
            r#"
            .odds-panel-window {
                background-color: transparent;
            }
            .odds-panel {
                background-color: rgba(28, 24, 19, 0.94);
                border: 1.5px solid #6b583e;
                border-radius: 10px;
                padding: 7px 10px;
            }
            .odds-panel.odds-dimmed {
                opacity: 0.72;
            }
            .odds-header-row {
                padding-bottom: 1px;
            }
            .odds-header {
                color: #b9ac97;
                font-size: 10.5px;
                font-weight: bold;
                letter-spacing: 0.4px;
            }
            .odds-idle {
                color: #8a7e6b;
                font-style: italic;
                font-size: 11px;
                padding: 2px 0;
            }
            .odds-pending {
                color: #e3b857;
                font-style: italic;
                font-size: 11px;
                padding: 2px 0;
            }
            .odds-setup-error {
                color: #de7366;
                font-size: 11px;
                padding: 2px 0;
            }
            .odds-numbers-row {
                padding: 1px 0;
            }
            .odds-number {
                font-size: 12.5px;
                font-weight: bold;
                font-family: monospace;
            }
            .odds-win  { color: #78c27a; }
            .odds-tie  { color: #e3b857; }
            .odds-loss { color: #de7366; }
            .odds-bar {
                border-radius: 3px;
            }
            "#,
        );
        gtk4::style_context_add_provider_for_display(
            &WidgetExt::display(window),
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::format_pct;

    #[test]
    fn extreme_odds_are_capped() {
        assert_eq!(format_pct(100.0), "100%");
        assert_eq!(format_pct(99.5), ">99%");
        assert_eq!(format_pct(99.0), ">99%");
        assert_eq!(format_pct(0.0), "0%");
        assert_eq!(format_pct(0.5), "<1%");
        assert_eq!(format_pct(1.0), "<1%");
    }

    #[test]
    fn midrange_odds_show_one_decimal() {
        assert_eq!(format_pct(50.0), "50.0%");
        assert_eq!(format_pct(45.25), "45.2%");
        assert_eq!(format_pct(1.1), "1.1%");
        assert_eq!(format_pct(98.9), "98.9%");
    }
}
