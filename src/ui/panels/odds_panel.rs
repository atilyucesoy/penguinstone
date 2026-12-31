//! Ultra-minimal Battlegrounds combat odds pill — just the numbers + slim bar.
//!
//! Styled in PenguinStone's earthly Hearthstone cedar/parchment/sage palette:
//! - No header text, no minimize bar — purely crisp `W / T / L` numbers and a
//!   thin proportional outcome bar.
//! - Anchored Top-Right and freely draggable via `layer.rs`.

use crate::i18n::{tr, trf};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use gdk4;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, CssProvider, DrawingArea, Label, Orientation, Window};

use crate::services::x11_geometry::WindowGeometry;
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use crate::ui::odds_viewmodel::{OddsDisplayState, OddsViewModel};
use crate::ui::panels::game_anchor::{self, GameAnchor};

/// Panel ID for the odds panel.
pub const ODDS_PANEL_ID: &str = "odds";

const UPDATE_INTERVAL_MS: u64 = 250;
/// Default 1080p Y position: centered directly above Bob the Bartender's portrait.
const BARTENDER_TOP_Y_1080: f64 = 24.0;
const ODDS_CONTENT_WIDTH_PX: i32 = 196;
const ODDS_EST_WIDTH_1080: f64 = 218.0;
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

    // Clip to a crisp rounded pill matching the overlay corner language
    let r = (height * 0.5).min(3.5);
    let _ = ctx.save();
    if width > r * 2.0 && height > 0.0 {
        ctx.new_sub_path();
        ctx.arc(width - r, r, r, -std::f64::consts::FRAC_PI_2, 0.0);
        ctx.arc(width - r, height - r, r, 0.0, std::f64::consts::FRAC_PI_2);
        ctx.arc(r, height - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
        ctx.arc(r, r, r, std::f64::consts::PI, 3.0 * std::f64::consts::FRAC_PI_2);
        ctx.close_path();
        ctx.clip();
    }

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
    let _ = ctx.restore();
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
        window.set_namespace("battlegrounds-tracker-odds-top");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);

        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Right, false);
        window.set_anchor(Edge::Bottom, false);
        window.set_margin(Edge::Top, 24);
        window.set_margin(Edge::Left, 850);
        window.add_css_class("odds-panel-window");

        let panel = GtkBox::new(Orientation::Vertical, 4);
        panel.add_css_class("odds-panel");

        let content = GtkBox::new(Orientation::Vertical, 4);
        content.add_css_class("odds-content");
        content.set_size_request(ODDS_CONTENT_WIDTH_PX, -1);
        panel.append(&content);

        window.set_child(Some(&panel));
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
        if game_width < 200 || game_height < 200 {
            return;
        }
        let geom = WindowGeometry {
            x: game_x,
            y: game_y,
            width: game_width,
            height: game_height,
        };
        let game_w_1080 = (game_width as f64) * (1080.0 / (game_height.max(1) as f64));
        let x = (game_w_1080 * 0.5 - ODDS_EST_WIDTH_1080 * 0.5).max(8.0);
        game_anchor::place(
            &self.window,
            &geom,
            GameAnchor::TopLeft {
                x,
                y: BARTENDER_TOP_Y_1080,
            },
        );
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
                let label = Label::new(Some(tr("Waiting for combat…")));
                label.add_css_class("odds-idle");
                label.set_xalign(0.0);
                content.append(&label);
            }
            OddsDisplayState::Pending => {
                let label = Label::new(Some(tr("Simulating…")));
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
            (trf("W {}", &[&format_pct(win)]), "odds-win"),
            (trf("T {}", &[&format_pct(tie)]), "odds-tie"),
            (trf("L {}", &[&format_pct(loss)]), "odds-loss"),
        ] {
            let lbl = Label::new(Some(&text));
            lbl.add_css_class("odds-number");
            lbl.add_css_class(css);
            lbl.set_xalign(0.5);
            row.append(&lbl);
        }
        content.append(&row);

        let segments: Vec<(f64, gdk4::RGBA)> = vec![
            (win, rgba("#7bc47f")),
            (tie, rgba("#e5bc5b")),
            (loss, rgba("#e07668")),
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
                background-color: rgba(22, 18, 14, 0.94);
                border: 1px solid rgba(148, 122, 82, 0.56);
                border-radius: 9px;
                padding: 6px 10px;
            }
            .odds-panel.odds-dimmed {
                opacity: 0.72;
            }
            .odds-idle {
                color: #aca08c;
                font-style: italic;
                font-size: 11px;
                padding: 1px 0;
            }
            .odds-pending {
                color: #e5bc5b;
                font-style: italic;
                font-size: 11px;
                padding: 1px 0;
            }
            .odds-setup-error {
                color: #e07668;
                font-size: 11px;
                padding: 1px 0;
            }
            .odds-numbers-row {
                padding: 1px 0;
            }
            .odds-number {
                font-size: 12.5px;
                font-weight: bold;
                font-family: monospace;
                font-feature-settings: "tnum" 1;
            }
            .odds-win  { color: #7bc47f; }
            .odds-tie  { color: #e5bc5b; }
            .odds-loss { color: #e07668; }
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
