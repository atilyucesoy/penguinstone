//! Combat odds panel displaying win/tie/loss percentages for the current combat.
//!
//! Standalone layer-shell window docked bottom-right above the leaderboard
//! (ticket-03 spec): three percentage numbers plus a proportional color bar
//! (green = win, tan = tie, red = loss). During Recruit the last combat's
//! result stays visible but dimmed. Transient sim failures hide the panel
//! silently; setup failures (Node.js missing) show a short visible message.
//!
//! Minimize/restore follows the established composition-guides pattern:
//! a minimize button on the panel hides it and shows a small restore button
//! window; the minimize state lives on the viewmodel.
//!
//! Opacity policy (Fix 4): the panel is styled at a steady, dim opacity in
//! BOTH phases — the live combat result is never shown at full opacity, so
//! combat start produces no brightening flash; the stale (Recruit) state is
//! only slightly dimmer. Extreme odds are shown honestly as `>99%` / `<1%`.
//! The color bar is drawn pixel-proportionally from the real allocation; it
//! always fills the full inner width for the same numbers.

use crate::ui::odds_viewmodel::{OddsDisplayState, OddsViewModel};
use crate::ui::theme;
use gdk4;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Label, Orientation, Window};
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use std::sync::Arc;
use std::sync::RwLock;
use std::time::Duration;

/// Panel ID for the odds panel.
pub const ODDS_PANEL_ID: &str = "odds";

/// Update interval for the odds panel polling timer (in milliseconds).
const UPDATE_INTERVAL_MS: u64 = 250;

/// Height reserved for the in-game leaderboard when docking above it.
const LEADERBOARD_RESERVE_PX: i32 = 110;

/// Side margin of the panel from the game window's right edge.
const GAME_MARGIN_RIGHT_PX: i32 = 20;

/// Horizontal padding inside the color bar row (leads to small side gutters).
const BAR_ROW_HPADDING_PX: i32 = 8;

/// Width of the odds-content box. The color bar is drawn on a full-width
/// drawing area, so segments may reach this width but the actual pixel math
/// always comes from the real allocation.
const ODDS_CONTENT_WIDTH_PX: i32 = 190;

/// Height of the proportional color bar in pixels.
const BAR_HEIGHT_PX: i32 = 6;

/// Steady panel opacity, applied in BOTH phases: the panel stays dim during
/// combat as well (no bright flash / full-opacity jump anywhere).
const PANEL_OPACITY: f64 = 0.75;

/// Slightly dimmer opacity for the stale (Recruit) state — a subtle
/// difference, never a brightening transition.
const PANEL_STALE_OPACITY: f64 = 0.6;

/// Render a percentage with the honesty rule: never show a naked extremity.
/// Predictions above 99% are displayed as `>99%`, below 1% as `<1%` — the
/// sampled simulation can never prove an outcome is impossible.
#[must_use]
pub fn format_pct(pct: f64) -> String {
    if pct >= 99.0 {
        ">99%".to_string()
    } else if pct <= 1.0 {
        "<1%".to_string()
    } else {
        format!("{pct:.1}%")
    }
}

/// Parse a theme hex color (`#rrggbb`) into [`gdk4::RGBA`]; nonzero-length
/// or malformed channels fall back to black.
fn rgba(hex: &str) -> gdk4::RGBA {
    const FALLBACK: u8 = 0;
    let channel = |r: std::ops::Range<usize>| {
        hex.get(r)
            .and_then(|s| u8::from_str_radix(s, 16).ok())
            .unwrap_or(FALLBACK)
    };
    gdk4::RGBA::new(
        f32::from(channel(1..3)) / 255.0,
        f32::from(channel(3..5)) / 255.0,
        f32::from(channel(5..7)) / 255.0,
        1.0,
    )
}

/// Draw the proportional three-segment color bar into the given snapshot
/// context: each segment width is its percentage share of the actual
/// allocation. The bar always spans the full allocation width.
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
    // Normalize so the sum of segments always fills the width exactly.
    let scale = if total > 0.0 { 100.0 / total } else { 0.0 };

    // Clear to transparent so the backing panel shows through untouched.
    let _ = ctx.save();
    ctx.set_operator(Operator::Clear);
    ctx.rectangle(0.0, 0.0, width, height);
    let _ = ctx.fill();
    let _ = ctx.restore();

    let mut offset = 0.0_f64;
    for (pct, rgba_color) in segments {
        let seg_w = (pct.max(0.0) * scale) / 100.0 * width;
        // Last segment clips to the right edge, keeping the bar full-width.
        let seg_w = if offset + seg_w > width {
            width - offset
        } else {
            seg_w
        };
        if seg_w > 0.0 {
            let (r, g, b) = (rgba_color.red(), rgba_color.green(), rgba_color.blue());
            ctx.set_source_rgba(f64::from(r), f64::from(g), f64::from(b), 1.0);
            ctx.rectangle(offset, 0.0, seg_w, height);
            let _ = ctx.fill();
            offset += seg_w;
        }
    }
}

/// The odds panel window plus its restore-button window.
pub struct OddsPanelWindow {
    /// The main panel window showing the odds.
    window: Window,
    /// Small restore button shown when minimized.
    restore_window: Window,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum ShownState {
    #[default]
    Hidden,
    Panel,
    RestoreButton,
}

impl OddsPanelWindow {
    /// Create a new odds panel window (starts hidden).
    pub fn new(viewmodel: Arc<RwLock<OddsViewModel>>) -> Self {
        let window = Self::build_main_window(&viewmodel);
        let restore_window = Self::build_restore_window(&viewmodel);

        window.set_visible(false);
        restore_window.set_visible(false);

        // Polling timer: re-render content when the viewmodel state changes
        // and manage main-vs-restore window visibility.
        let vm_clone = Arc::clone(&viewmodel);
        let window_weak = window.downgrade();
        let restore_weak = restore_window.downgrade();
        let last_hash = std::rc::Rc::new(std::cell::Cell::new(
            viewmodel.read().map(|vm| vm.state_hash()).unwrap_or(0),
        ));

        glib::timeout_add_local(Duration::from_millis(UPDATE_INTERVAL_MS), move || {
            let (Some(win), Some(restore)) = (window_weak.upgrade(), restore_weak.upgrade()) else {
                return glib::ControlFlow::Break;
            };

            let current_hash = vm_clone.read().map(|vm| vm.state_hash()).unwrap_or(0);
            if current_hash != last_hash.get() {
                last_hash.set(current_hash);
                let _ = Self::sync_visibility(&win, &restore, &vm_clone);
                Self::update_content(&win, &vm_clone);
            }
            glib::ControlFlow::Continue
        });

        Self {
            window,
            restore_window,
        }
    }

    /// Build the main odds panel window (layer shell, bottom-right docked).
    fn build_main_window(viewmodel: &Arc<RwLock<OddsViewModel>>) -> Window {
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

        // Docked bottom-right: anchored to both bottom and right edges,
        // margins set by update_geometry relative to the game window.
        window.set_anchor(Edge::Top, false);
        window.set_anchor(Edge::Right, true);
        window.set_anchor(Edge::Bottom, true);
        window.set_anchor(Edge::Left, false);

        window.add_css_class("odds-panel-window");

        // Panel container
        let panel = GtkBox::new(Orientation::Vertical, 0);
        panel.add_css_class("odds-panel");

        // Header row: "Odds vs <name>" + minimize button
        let header_row = GtkBox::new(Orientation::Horizontal, 6);
        header_row.add_css_class("odds-header-row");

        let header = Label::new(Some("Odds"));
        header.add_css_class("odds-header");
        header.add_css_class("tracker-header");
        header.set_hexpand(true);
        header.set_xalign(0.0);
        header.set_valign(gtk4::Align::Center);
        header_row.append(&header);

        let minimize_btn = Button::with_label("–");
        minimize_btn.add_css_class("minimize-button");
        minimize_btn.set_sensitive(true);
        {
            let vm = Arc::clone(viewmodel);
            minimize_btn.connect_clicked(move |_| {
                if let Ok(mut vm) = vm.write() {
                    vm.toggle_minimized();
                }
            });
        }
        header_row.append(&minimize_btn);

        panel.append(&header_row);

        // Content area — rebuilt by update_content
        let content = GtkBox::new(Orientation::Vertical, 4);
        content.add_css_class("odds-content");
        content.set_size_request(ODDS_CONTENT_WIDTH_PX + BAR_ROW_HPADDING_PX * 2, -1);
        panel.append(&content);

        window.set_child(Some(&panel));
        Self::apply_css(&window);

        window
    }

    /// Build the small restore button window (same geometry as the panel).
    fn build_restore_window(viewmodel: &Arc<RwLock<OddsViewModel>>) -> Window {
        let window = Window::builder()
            .title("Combat Odds (restore)")
            .decorated(false)
            .resizable(false)
            .modal(false)
            .build();

        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("battlegrounds-tracker-odds-restore");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);

        window.set_anchor(Edge::Top, false);
        window.set_anchor(Edge::Right, true);
        window.set_anchor(Edge::Bottom, true);
        window.set_anchor(Edge::Left, false);

        window.add_css_class("odds-restore-window");

        let button = Button::new();
        let btn_box = GtkBox::new(Orientation::Horizontal, 6);
        btn_box.add_css_class("restore-button-container");
        let icon = Label::new(Some("^"));
        icon.add_css_class("restore-button-icon");
        btn_box.append(&icon);
        let text = Label::new(Some("Odds"));
        text.add_css_class("restore-button-text");
        btn_box.append(&text);
        button.set_child(Some(&btn_box));
        {
            let vm = Arc::clone(viewmodel);
            button.connect_clicked(move |_| {
                if let Ok(mut vm) = vm.write() {
                    vm.restore();
                }
            });
        }

        window.set_child(Some(&button));
        window
    }

    /// Show the main panel window.
    ///
    /// Content and panel-vs-restore-button selection are managed by the
    /// polling timer; this only makes the panel visible.
    pub fn show(&self) {
        self.window.set_visible(true);
        self.restore_window.set_visible(false);
    }

    /// Hide both windows entirely.
    pub fn hide(&self) {
        self.window.set_visible(false);
        self.restore_window.set_visible(false);
    }

    /// Check if either window is visible.
    pub fn is_visible(&self) -> bool {
        self.window.is_visible() || self.restore_window.is_visible()
    }

    /// Update position of both windows based on Hearthstone window geometry.
    ///
    /// Docks the panel bottom-right of the game window, above the leaderboard
    /// area (reserve space in-between plus a small gap).
    pub fn update_geometry(&self, game_x: i32, game_y: i32, game_width: u32, game_height: u32) {
        let Some(display) = gdk4::Display::default() else {
            tracing::debug!("No default display available for odds panel geometry");
            return;
        };
        let monitors = display.monitors();

        for i in 0..monitors.n_items() {
            if let Some(item) = monitors.item(i)
                && let Ok(monitor) = item.downcast::<gdk4::Monitor>()
            {
                let mon_geom = monitor.geometry();

                // Game window's top-left corner determines the monitor
                if game_x >= mon_geom.x()
                    && game_x < mon_geom.x() + mon_geom.width()
                    && game_y >= mon_geom.y()
                    && game_y < mon_geom.y() + mon_geom.height()
                {
                    // Anchor to bottom-right of the game window.
                    let game_bottom = game_y + game_height as i32;
                    let monitor_bottom = mon_geom.y() + mon_geom.height();
                    let monitor_right = mon_geom.x() + mon_geom.width();
                    let game_right = game_x + game_width as i32;

                    let margin_bottom =
                        monitor_bottom.saturating_sub(game_bottom) + LEADERBOARD_RESERVE_PX;
                    let margin_right =
                        monitor_right.saturating_sub(game_right) + GAME_MARGIN_RIGHT_PX;

                    tracing::debug!(
                        "Odds panel on monitor {} margins (bottom={}, right={})",
                        i,
                        margin_bottom,
                        margin_right
                    );

                    for window in [&self.window, &self.restore_window] {
                        window.set_monitor(&monitor);
                        window.set_margin(Edge::Bottom, margin_bottom);
                        window.set_margin(Edge::Right, margin_right);
                    }
                    return;
                }
            }
        }

        // Fallback: dock into the screen's bottom-right corner
        tracing::debug!("Could not find monitor for odds panel geometry, using fallback");
        for window in [&self.window, &self.restore_window] {
            window.set_margin(Edge::Bottom, LEADERBOARD_RESERVE_PX);
            window.set_margin(Edge::Right, GAME_MARGIN_RIGHT_PX);
        }
    }

    /// Show/hide the main panel vs restore button based on viewmodel state.
    fn sync_visibility(
        window: &Window,
        restore: &Window,
        viewmodel: &Arc<RwLock<OddsViewModel>>,
    ) -> ShownState {
        let target = viewmodel
            .read()
            .map(|vm| {
                if vm.should_show_panel() {
                    ShownState::Panel
                } else if vm.should_show_restore_button() {
                    ShownState::RestoreButton
                } else {
                    ShownState::Hidden
                }
            })
            .unwrap_or(ShownState::Hidden);

        window.set_visible(target == ShownState::Panel);
        restore.set_visible(target == ShownState::RestoreButton);
        target
    }

    /// Rebuild the panel content from the current viewmodel state.
    fn update_content(window: &Window, viewmodel: &Arc<RwLock<OddsViewModel>>) {
        // The content may sit inside the panel-size container.
        let child = window.child();
        let child = match child.as_ref().and_then(|c| c.downcast_ref::<crate::ui::zoom::ZoomBin>()) {
            Some(bin) => bin.first_child(),
            None => child,
        };
        let Some(panel) = child.and_downcast::<GtkBox>() else {
            return;
        };
        // panel children: [header_row, content]
        let Some(content) = panel.last_child().and_downcast::<GtkBox>() else {
            return;
        };

        // Clear existing children
        while let Some(child) = content.first_child() {
            content.remove(&child);
        }

        let Ok(vm) = viewmodel.read() else {
            return;
        };

        // Dim the whole panel during Recruit (stale-result mode).
        panel.remove_css_class("odds-dimmed");
        if vm.is_stale() {
            panel.add_css_class("odds-dimmed");
        }

        // Update header text ("Odds vs <name>") — header is first child of panel
        if let Some(header_row) = panel.first_child().and_downcast::<GtkBox>()
            && let Some(header) = header_row.first_child().and_downcast::<Label>()
        {
            let title = match vm.opponent_name() {
                Some(name) if !name.is_empty() => format!("Odds vs {name}"),
                _ => "Odds".to_string(),
            };
            header.set_text(&title);
        }

        match vm.display_state() {
            OddsDisplayState::Idle => {
                let label = Label::new(Some("Waiting for combat…"));
                label.add_css_class("odds-idle");
                content.append(&label);
            }
            OddsDisplayState::Pending => {
                let label = Label::new(Some("Computing odds…"));
                label.add_css_class("odds-idle");
                content.append(&label);
            }
            OddsDisplayState::Hidden => {
                // Guard: do not render while hidden.
            }
            OddsDisplayState::SetupError(message) => {
                let label = Label::new(Some(message));
                label.add_css_class("odds-setup-error");
                label.set_wrap(true);
                label.set_wrap_mode(gtk4::pango::WrapMode::Word);
                label.set_xalign(0.0);
                label.set_max_width_chars(40);
                content.append(&label);
            }
            OddsDisplayState::Result => Self::show_result(&content, &vm),
        }
    }

    /// Render the three percentages and the proportional color bar.
    fn show_result(content: &GtkBox, vm: &OddsViewModel) {
        let (Some(win), Some(tie), Some(loss), Some(sims)) =
            (vm.win_pct(), vm.tie_pct(), vm.loss_pct(), vm.sims())
        else {
            return;
        };

        // Numbers row: three labels sharing available space evenly. Extreme
        // odds are rendered honestly: >99% / <1% (never a naked 100.0%).
        let numbers_row = GtkBox::new(Orientation::Horizontal, 0);
        numbers_row.add_css_class("odds-numbers-row");

        for (text, css) in [
            (format!("W {}", format_pct(win)), "odds-win"),
            (format!("T {}", format_pct(tie)), "odds-tie"),
            (format!("L {}", format_pct(loss)), "odds-loss"),
        ] {
            let label = Label::new(Some(&text));
            label.add_css_class("odds-number");
            label.add_css_class(css);
            // Centered within its even third so the labels visually match
            // the proportional bar segments below.
            label.set_hexpand(true);
            label.set_xalign(0.5);
            numbers_row.append(&label);
        }
        content.append(&numbers_row);

        // Proportional color bar: a single full-width drawing area. Pixel
        // math comes from the actual allocation at draw time, so segments
        // are strictly proportional to the three percentages and span the
        // full inner width — identical for the same numbers at any panel
        // width (GTK's box space-distribution is not proportional, so we do
        // not delegate segment widths to layout).
        let bar_row = GtkBox::new(Orientation::Horizontal, 0);
        bar_row.add_css_class("odds-bar-row");

        let segments: Vec<(f64, gdk4::RGBA)> = [
            (win, rgba(theme::colors::DIFFICULTY_EASY)),
            (tie, rgba(theme::colors::TIER_S)),
            (loss, rgba(theme::colors::DIFFICULTY_HARD)),
        ]
        .into_iter()
        .collect();

        let bar = gtk4::DrawingArea::new();
        bar.set_content_height(BAR_HEIGHT_PX);
        bar.set_hexpand(true);
        bar.set_draw_func(move |_, ctx, width, height| {
            draw_proportional_bar(ctx, width, height, &segments);
        });
        bar_row.append(&bar);
        content.append(&bar_row);

        // Sims footer
        let sims_label = Label::new(Some(&format!("{sims} sims")));
        sims_label.add_css_class("odds-sims");
        sims_label.set_xalign(1.0);
        content.append(&sims_label);
    }

    /// Apply CSS styling for the odds windows.
    fn apply_css(window: &Window) {
        let css = format!(
            r#"
            .odds-panel-window {{
                background-color: transparent;
            }}
            .odds-restore-window {{
                background-color: transparent;
            }}
            .odds-panel {{
                background-color: {bg_primary};
                border-radius: 8px;
                padding: 8px;
                /* Steady, dim styling in BOTH phases: the combat result is
                   never shown at full opacity, so combat start produces no
                   brightening flash. */
                opacity: {panel_opacity};
            }}
            .odds-panel.odds-dimmed {{
                opacity: {panel_stale_opacity};
            }}
            .odds-header-row {{
                margin-bottom: 6px;
            }}
            .odds-header {{
                font-size: 13px;
            }}
            .odds-idle {{
                color: {text_muted};
                font-style: italic;
                font-size: 12px;
                padding: 4px;
            }}
            .odds-setup-error {{
                color: {error};
                font-size: 12px;
                padding: 4px;
            }}
            .odds-numbers-row {{
                margin: 0 2px;
            }}
            .odds-number {{
                font-size: 13px;
                font-weight: 600;
            }}
            .odds-win {{ color: {odds_win}; }}
            .odds-tie {{ color: {odds_tie}; }}
            .odds-loss {{ color: {odds_loss}; }}
            .odds-bar-row {{
                margin-bottom: 4px;
                margin-left: 1px;
                margin-right: 1px;
            }}
            .odds-sims {{
                color: {text_disabled};
                font-size: 10px;
            }}
            "#,
            bg_primary = theme::colors::BG_PRIMARY,
            text_muted = theme::colors::TEXT_MUTED,
            error = theme::colors::ERROR,
            text_disabled = theme::colors::TEXT_DISABLED,
            odds_win = theme::colors::DIFFICULTY_EASY,
            odds_tie = theme::colors::TIER_S,
            odds_loss = theme::colors::DIFFICULTY_HARD,
            panel_opacity = PANEL_OPACITY,
            panel_stale_opacity = PANEL_STALE_OPACITY,
        );

        let provider = gtk4::CssProvider::new();
        provider.load_from_string(&css);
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

    // Extreme predictions must be shown honestly (>99% / <1%), never as a
    // naked 100.0% / 0.0% that implies the outcome is certain/impossible.
    #[test]
    fn extreme_odds_are_capped() {
        assert_eq!(format_pct(100.0), ">99%");
        assert_eq!(format_pct(99.5), ">99%");
        assert_eq!(format_pct(99.0), ">99%");
        assert_eq!(format_pct(0.0), "<1%");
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
