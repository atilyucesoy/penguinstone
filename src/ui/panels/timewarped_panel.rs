//! Battlegrounds Timewarped Tavern overlay — floats tier & placement stats
//! directly above each offered Timewarped card.
//!
//! Tracks each card by `entity_id` via [`crate::services::bg_timewarped_shop`]:
//! - Appears only when Hearthstone visually reveals the Timewarped shop (`BEGIN`),
//!   never early during combat animations.
//! - Automatically re-centers and keeps stats attached to the exact same minion
//!   when the player buys a 1-Chronum card (remaining cards shift slots), when a
//!   card transforms (`CHANGE_ENTITY`), or when shop positions reorder.
//! - Uses click-through stat badges + one compact interactive top pill bar
//!   (`Timewarped Tavern` + `High MMR` toggle + `✕` hide for current visit).

use crate::i18n::{tr, trf};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, CssProvider, GestureClick, Label, Orientation, Window};

use crate::services::bg_hero_stats::MmrBracket;
use crate::services::bg_timewarped_shop::{self, TimewarpedOffer, TIMEWARPED_REV};
use crate::services::bg_timewarped_stats::BgTimewarpedStatsService;
use crate::services::mmr::GAME_GEOMETRY;
use crate::services::x11_geometry::WindowGeometry;
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use crate::ui::panels::game_anchor::{self, GameAnchor};
use crate::ui::user_layout;

const UPDATE_INTERVAL_MS: u64 = 180;
const MAX_SLOTS: usize = 5;

struct OfferSlotWidgets {
    win: Window,
    card_box: GtkBox,
    name_lbl: Label,
    cost_lbl: Label,
    tier_lbl: Label,
    avg_lbl: Label,
    best_lbl: Label,
    impact_lbl: Label,
}

/// Self-contained Timewarped Tavern floating overlay manager.
pub struct TimewarpedPanel {
    header_win: Window,
    high_mmr_btn: Label,
    slots: Vec<OfferSlotWidgets>,
    last_sig: Cell<u64>,
    dismissed_visit: Rc<Cell<u64>>,
    placed_geom: Cell<Option<(i32, i32, u32, u32)>>,
}

impl TimewarpedPanel {
    /// Create the Timewarped Tavern overlay windows (starts hidden, polls live state).
    pub fn new() -> Rc<Self> {
        let header_win = Window::builder()
            .title("Timewarped Tavern")
            .decorated(false)
            .resizable(false)
            .modal(false)
            .build();
        header_win.init_layer_shell();
        header_win.set_layer(Layer::Overlay);
        header_win.set_namespace("battlegrounds-tracker-timewarped-bar");
        header_win.set_exclusive_zone(-1);
        header_win.set_keyboard_mode(KeyboardMode::None);
        header_win.set_anchor(Edge::Top, true);
        header_win.set_anchor(Edge::Left, true);
        header_win.set_anchor(Edge::Right, false);
        header_win.set_anchor(Edge::Bottom, false);
        header_win.add_css_class("tw-overlay-window");

        let header_box = GtkBox::new(Orientation::Horizontal, 8);
        header_box.add_css_class("tw-bar");

        let title_lbl = Label::new(Some(tr("Timewarped")));
        title_lbl.add_css_class("tw-title");
        header_box.append(&title_lbl);

        let high_mmr_btn = Label::new(Some(tr("High MMR")));
        high_mmr_btn.add_css_class("tw-mmr-toggle");
        header_box.append(&high_mmr_btn);

        let close_btn = Label::new(Some("✕"));
        close_btn.add_css_class("tw-close-btn");
        header_box.append(&close_btn);

        header_win.set_child(Some(&header_box));
        Self::apply_css(&header_win);
        header_win.set_visible(false);

        // Five click-through stat cards floated directly above each offered card
        let mut slots = Vec::with_capacity(MAX_SLOTS);
        for _ in 0..MAX_SLOTS {
            let win = Window::builder()
                .title("Timewarped Card Stats")
                .decorated(false)
                .resizable(false)
                .modal(false)
                .build();
            win.init_layer_shell();
            win.set_layer(Layer::Overlay);
            win.set_namespace("battlegrounds-tracker-timewarped-slot");
            win.set_exclusive_zone(-1);
            win.set_keyboard_mode(KeyboardMode::None);
            win.set_anchor(Edge::Top, true);
            win.set_anchor(Edge::Left, true);
            win.set_anchor(Edge::Right, false);
            win.set_anchor(Edge::Bottom, false);
            win.add_css_class("tw-overlay-window");

            let card_box = GtkBox::new(Orientation::Vertical, 3);
            card_box.add_css_class("tw-slot-card");

            // Row 0: short card name + optional Chronum cost chip
            let row0 = GtkBox::new(Orientation::Horizontal, 4);
            let name_lbl = Label::new(None);
            name_lbl.add_css_class("tw-card-name");
            name_lbl.set_hexpand(true);
            name_lbl.set_xalign(0.0);
            name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            name_lbl.set_max_width_chars(18);
            let cost_lbl = Label::new(None);
            cost_lbl.add_css_class("tw-cost-chip");
            cost_lbl.set_visible(false);
            row0.append(&name_lbl);
            row0.append(&cost_lbl);

            // Row 1: Tier badge + Avg placement + BEST pill
            let row1 = GtkBox::new(Orientation::Horizontal, 5);
            let tier_lbl = Label::new(Some("—"));
            tier_lbl.add_css_class("tw-tier-badge");
            let avg_lbl = Label::new(Some("—"));
            avg_lbl.add_css_class("tw-avg");
            avg_lbl.set_hexpand(true);
            avg_lbl.set_xalign(0.0);
            let best_lbl = Label::new(Some(tr("★ BEST")));
            best_lbl.add_css_class("tw-best-badge");
            best_lbl.set_visible(false);
            row1.append(&tier_lbl);
            row1.append(&avg_lbl);
            row1.append(&best_lbl);

            // Row 2: Impact vs average + sample size
            let impact_lbl = Label::new(None);
            impact_lbl.add_css_class("tw-impact");
            impact_lbl.set_xalign(0.0);

            card_box.append(&row0);
            card_box.append(&row1);
            card_box.append(&impact_lbl);

            win.set_child(Some(&card_box));
            crate::ui::layer::set_click_through(&win, true);
            win.set_visible(false);

            slots.push(OfferSlotWidgets {
                win,
                card_box,
                name_lbl,
                cost_lbl,
                tier_lbl,
                avg_lbl,
                best_lbl,
                impact_lbl,
            });
        }

        let dismissed_visit = Rc::new(Cell::new(0u64));

        // Wire High MMR toggle (shares bracket preference with BG Hero Picker)
        {
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                let next = if matches!(user_layout::bg_hero_mmr_bracket(), MmrBracket::All) {
                    MmrBracket::Top10
                } else {
                    MmrBracket::All
                };
                user_layout::set_bg_hero_mmr_bracket(next);
            });
            high_mmr_btn.add_controller(click);
        }

        let panel = Rc::new(Self {
            header_win,
            high_mmr_btn,
            slots,
            last_sig: Cell::new(0),
            dismissed_visit: Rc::clone(&dismissed_visit),
            placed_geom: Cell::new(None),
        });

        // Wire close button: hides for this Timewarped shop visit only
        {
            let weak = Rc::downgrade(&panel);
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                if let Some(p) = weak.upgrade() {
                    let snap = bg_timewarped_shop::live();
                    p.dismissed_visit.set(snap.visit_id);
                    p.hide_all();
                }
            });
            close_btn.add_controller(click);
        }

        let weak = Rc::downgrade(&panel);
        glib::timeout_add_local(Duration::from_millis(UPDATE_INTERVAL_MS), move || {
            match weak.upgrade() {
                Some(p) => {
                    p.tick();
                    glib::ControlFlow::Continue
                }
                None => glib::ControlFlow::Break,
            }
        });

        panel
    }

    fn hide_all(&self) {
        if self.header_win.is_visible() {
            self.header_win.set_visible(false);
        }
        for slot in &self.slots {
            if slot.win.is_visible() {
                slot.win.set_visible(false);
            }
        }
    }

    fn tick(&self) {
        let in_menu = crate::services::mmr::MENU_VISIBLE.load(Ordering::Relaxed);
        let in_constructed = crate::ui::constructed_overlay::is_constructed_active();
        let enabled = user_layout::bg_timewarped_visible();
        let snap = bg_timewarped_shop::live();

        if !enabled
            || in_menu
            || in_constructed
            || !snap.visible
            || snap.offers.is_empty()
            || self.dismissed_visit.get() == snap.visit_id
        {
            self.hide_all();
            self.last_sig.set(0);
            return;
        }

        let Some(game) = GAME_GEOMETRY
            .lock()
            .ok()
            .and_then(|g| *g)
            .filter(|g| g.width >= 200 && g.height >= 200)
        else {
            self.hide_all();
            return;
        };

        let bracket = user_layout::bg_hero_mmr_bracket();
        let high_on = !matches!(bracket, MmrBracket::All);
        let active_bracket = if high_on {
            MmrBracket::Top10
        } else {
            MmrBracket::All
        };

        let stats_svc = BgTimewarpedStatsService::global();
        let geom_key = (game.x, game.y, game.width, game.height);
        let mut sig: u64 = 19;
        sig = sig
            .wrapping_mul(31)
            .wrapping_add(TIMEWARPED_REV.load(Ordering::Relaxed));
        sig = sig.wrapping_mul(31).wrapping_add(stats_svc.revision());
        sig = sig
            .wrapping_mul(31)
            .wrapping_add(active_bracket.percentile() as u64);
        sig = sig.wrapping_mul(31).wrapping_add(snap.visit_id);
        sig = sig.wrapping_mul(31).wrapping_add(snap.offers.len() as u64);
        for o in &snap.offers {
            sig = sig.wrapping_mul(31).wrapping_add(o.entity_id as u64);
        }

        let moved = self.placed_geom.get() != Some(geom_key);
        if sig == self.last_sig.get() && !moved && self.header_win.is_visible() {
            return;
        }
        self.last_sig.set(sig);
        self.placed_geom.set(Some(geom_key));

        // Update High MMR toggle pill appearance
        if high_on {
            self.high_mmr_btn.set_text(tr("★ High MMR"));
            self.high_mmr_btn.add_css_class("active");
        } else {
            self.high_mmr_btn.set_text(tr("High MMR"));
            self.high_mmr_btn.remove_css_class("active");
        }

        // Look up stats for every offered card and identify the single strongest option
        let looked_up: Vec<_> = snap
            .offers
            .iter()
            .take(MAX_SLOTS)
            .map(|o| {
                let multi = stats_svc.lookup(&o.card_id);
                let stat = multi.as_ref().and_then(|m| m.get(active_bracket)).cloned();
                (o, stat)
            })
            .collect();

        let best_idx: Option<usize> = if looked_up.len() > 1 {
            looked_up
                .iter()
                .enumerate()
                .filter_map(|(i, (_, s))| s.as_ref().map(|st| (i, st.impact, st.avg_placement)))
                .min_by(|a, b| {
                    a.1.partial_cmp(&b.1)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| {
                            a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal)
                        })
                })
                .map(|(i, _, _)| i)
        } else {
            None
        };

        for (i, slot) in self.slots.iter().enumerate() {
            if i >= looked_up.len() {
                slot.win.set_visible(false);
                continue;
            }
            let (offer, stat) = &looked_up[i];
            Self::populate_slot(slot, offer, stat.as_ref(), best_idx == Some(i));
        }

        self.place_all(&game, looked_up.len());
    }

    fn populate_slot(
        slot: &OfferSlotWidgets,
        offer: &TimewarpedOffer,
        stat: Option<&crate::services::bg_timewarped_stats::TimewarpedCardStat>,
        is_best: bool,
    ) {
        let short_name = short_offer_name(&offer.name);
        slot.name_lbl.set_text(short_name);

        if let Some(c) = offer.cost
            && c > 0
        {
            slot.cost_lbl.set_text(&format!("{c}C"));
            slot.cost_lbl.set_visible(true);
        } else {
            slot.cost_lbl.set_visible(false);
        }

        slot.card_box.remove_css_class("best");
        if is_best {
            slot.card_box.add_css_class("best");
        }
        slot.best_lbl.set_visible(is_best);

        for cls in ["tier-s", "tier-a", "tier-b", "tier-c", "tier-d"] {
            slot.tier_lbl.remove_css_class(cls);
        }
        slot.avg_lbl.remove_css_class("avg-good");
        slot.avg_lbl.remove_css_class("avg-bad");
        slot.impact_lbl.remove_css_class("imp-good");
        slot.impact_lbl.remove_css_class("imp-bad");

        if let Some(st) = stat {
            slot.tier_lbl.set_text(&st.tier_letter().to_string());
            slot.tier_lbl.add_css_class(st.tier_css_class());
            slot.tier_lbl.set_visible(true);

            let avg_txt = if st.is_low_sample() {
                trf("Avg {}*", &[&format!("{:.2}", st.avg_placement)])
            } else {
                trf("Avg {}", &[&format!("{:.2}", st.avg_placement)])
            };
            slot.avg_lbl.set_text(&avg_txt);
            if st.impact <= -0.10 || st.avg_placement <= 3.85 {
                slot.avg_lbl.add_css_class("avg-good");
            } else if st.impact >= 0.15 || st.avg_placement >= 4.35 {
                slot.avg_lbl.add_css_class("avg-bad");
            }

            let sign = if st.impact > 0.0 { "+" } else { "" };
            slot.impact_lbl.set_text(&trf(
                "Impact {}  ·  {}g",
                &[&format!("{sign}{:.2}", st.impact), &st.data_points],
            ));
            if st.impact <= -0.05 {
                slot.impact_lbl.add_css_class("imp-good");
            } else if st.impact >= 0.08 {
                slot.impact_lbl.add_css_class("imp-bad");
            }
            slot.impact_lbl.set_visible(true);
        } else {
            slot.tier_lbl.set_visible(false);
            slot.avg_lbl.set_text(tr("No data yet"));
            slot.impact_lbl.set_visible(false);
        }
    }

    fn place_all(&self, game: &WindowGeometry, count: usize) {
        if count == 0 {
            self.hide_all();
            return;
        }
        let game_w_1080 = (game.width as f64) * (1080.0 / (game.height.max(1) as f64));
        let cx = game_w_1080 * 0.5;

        // Compact header bar centered above the Timewarped shop cards
        let header_w_est = 232.0;
        let hx = (cx - header_w_est * 0.5).max(16.0);
        game_anchor::place(&self.header_win, game, GameAnchor::TopLeft { x: hx, y: 184.0 });
        if !self.header_win.is_visible() {
            self.header_win.set_visible(true);
        }
        game_anchor::refit(&self.header_win);

        // Card badge geometry tuned for Hearthstone's centered ChoiceCardMgr row (1..5 cards)
        let (pitch, badge_w, badge_y) = match count {
            1 => (0.0, 194.0, 236.0),
            2 => (310.0, 194.0, 236.0),
            3 => (284.0, 194.0, 236.0),
            4 => (254.0, 190.0, 236.0),
            _ => (220.0, 184.0, 236.0),
        };

        for (i, slot) in self.slots.iter().enumerate() {
            if i >= count {
                if slot.win.is_visible() {
                    slot.win.set_visible(false);
                }
                continue;
            }
            slot.card_box.set_size_request(badge_w as i32, -1);
            let offset_from_center = (i as f64) - (count as f64 - 1.0) * 0.5;
            let card_cx = cx + offset_from_center * pitch;
            let x = (card_cx - badge_w * 0.5).max(6.0);
            game_anchor::place(&slot.win, game, GameAnchor::TopLeft { x, y: badge_y });
            if !slot.win.is_visible() {
                slot.win.set_visible(true);
            }
            game_anchor::refit(&slot.win);
        }
    }

    fn apply_css(window: &Window) {
        let css = CssProvider::new();
        css.load_from_string(
            r#"
            .tw-overlay-window {
                background-color: transparent;
            }
            .tw-bar {
                background-color: rgba(22, 18, 14, 0.94);
                border: 1px solid rgba(148, 122, 82, 0.56);
                border-radius: 9px;
                padding: 5px 10px;
            }
            .tw-title {
                color: #e5bc5b;
                font-weight: bold;
                font-size: 11px;
                letter-spacing: 0.3px;
            }
            .tw-mmr-toggle {
                font-size: 10px;
                font-weight: bold;
                color: #cfc3af;
                background-color: rgba(42, 35, 27, 0.92);
                border: 1px solid rgba(148, 122, 82, 0.42);
                border-radius: 6px;
                padding: 2px 8px;
                transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
            }
            .tw-mmr-toggle:hover {
                background-color: rgba(62, 52, 39, 0.96);
                border-color: rgba(229, 188, 91, 0.65);
                color: #f2eadc;
            }
            .tw-mmr-toggle.active {
                background-color: rgba(74, 124, 77, 0.50);
                border-color: #7bc47f;
                color: #ffffff;
            }
            .tw-close-btn {
                font-size: 10px;
                font-weight: bold;
                color: #cfc3af;
                padding: 1px 6px;
                border-radius: 5px;
                background-color: rgba(148, 122, 82, 0.16);
                border: 1px solid rgba(148, 122, 82, 0.38);
                transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
            }
            .tw-close-btn:hover {
                background-color: rgba(181, 134, 48, 0.38);
                border-color: #e5bc5b;
                color: #fff6e6;
            }
            .tw-slot-card {
                background-color: rgba(22, 18, 14, 0.94);
                border: 1px solid rgba(148, 122, 82, 0.56);
                border-radius: 9px;
                padding: 6px 9px;
            }
            .tw-slot-card.best {
                border-color: #e5bc5b;
                background-color: rgba(38, 31, 22, 0.96);
            }
            .tw-card-name {
                color: #cfc3af;
                font-size: 9.5px;
                font-weight: bold;
            }
            .tw-cost-chip {
                color: #17130f;
                background-color: #7db4cf;
                border-radius: 4px;
                padding: 0px 4px;
                font-size: 8.5px;
                font-weight: bold;
                font-family: monospace;
                font-feature-settings: "tnum" 1;
            }
            .tw-tier-badge {
                font-weight: bold;
                font-size: 11px;
                font-family: monospace;
                padding: 1px 6px;
                border-radius: 4px;
                background-color: rgba(18, 15, 11, 0.90);
                border: 1px solid currentColor;
            }
            .tw-tier-badge.tier-s { color: #e5bc5b; }
            .tw-tier-badge.tier-a { color: #7bc47f; }
            .tw-tier-badge.tier-b { color: #7db4cf; }
            .tw-tier-badge.tier-c { color: #d9a062; }
            .tw-tier-badge.tier-d { color: #e07668; }
            .tw-avg {
                color: #f2eadc;
                font-weight: bold;
                font-size: 11.5px;
                font-family: monospace;
                font-feature-settings: "tnum" 1;
            }
            .tw-avg.avg-good { color: #7bc47f; }
            .tw-avg.avg-bad  { color: #e07668; }
            .tw-best-badge {
                font-size: 8.5px;
                font-weight: bold;
                color: #17130f;
                background-color: #e5bc5b;
                border-radius: 4px;
                padding: 1px 4px;
            }
            .tw-impact {
                color: #aca08c;
                font-size: 9.5px;
                font-family: monospace;
                font-feature-settings: "tnum" 1;
            }
            .tw-impact.imp-good { color: #7bc47f; }
            .tw-impact.imp-bad  { color: #e07668; }
            "#,
        );
        gtk4::style_context_add_provider_for_display(
            &WidgetExt::display(window),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

/// The offer without the "Timewarped" every card of this shop carries.
fn short_offer_name(name: &str) -> &str {
    if let Some(short) = name.strip_prefix("Timewarped ") {
        return short;
    }
    name.rsplit_once(' ')
        .filter(|(_, last)| last.starts_with("chronodistordu"))
        .map_or(name, |(short, _)| short)
}

#[cfg(test)]
mod tests {
    use super::short_offer_name;

    #[test]
    fn drops_the_shop_word() {
        assert_eq!(short_offer_name("Timewarped New Recruit"), "New Recruit");
        assert_eq!(short_offer_name("Artiste chronodistordue"), "Artiste");
        assert_eq!(short_offer_name("Power of Zerek"), "Power of Zerek");
    }
}
