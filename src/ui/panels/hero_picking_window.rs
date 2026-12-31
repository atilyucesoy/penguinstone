//! Battlegrounds Hero Picker Helper — positioned physically above each offered hero.
//!
//! Renders:
//! - One click-through tavern stat card floating directly above each offered hero
//!   portrait on the Hero Selection screen (preserving Hearthstone's exact
//!   left-to-right `Entities[0..n]` order): Tier badge (`S`–`D`), Avg Placement,
//!   Top-4 Winrate, 1st Place %, a gold `★ BEST` badge on the strongest pick,
//!   and a High-MMR divergence indicator when performance differs significantly.
//! - One compact interactive pill bar centered above the hero cards with a single
//!   **`High MMR`** toggle (`All MMR` ↔ `High MMR ~7.2k+`) and a `✕` close button.
//!
//! Auto-shows during Hero Selection and auto-hides once a hero is picked.

use crate::i18n::{tr, trf};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, CssProvider, GestureClick, Label, Orientation, Window};

use crate::services::bg_hero_stats::MmrBracket;
use crate::services::mmr::GAME_GEOMETRY;
use crate::services::x11_geometry::WindowGeometry;
use crate::ui::hero_picking_viewmodel::{HeroChoiceDisplay, HeroPickingViewModel, LoadingState};
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use crate::ui::panels::game_anchor::{self, GameAnchor};
use crate::ui::user_layout;

const UPDATE_INTERVAL_MS: u64 = 200;
const MAX_HERO_SLOTS: usize = 4;

/// A single click-through stat card floated directly above an offered hero.
struct HeroSlotWidgets {
    win: Window,
    card_box: GtkBox,
    tier_lbl: Label,
    avg_lbl: Label,
    best_lbl: Label,
    winrate_lbl: Label,
    diff_lbl: Label,
}

/// Manages the floating Hero Picker header bar and per-hero stat cards.
pub struct HeroPickingWindow {
    header_win: Window,
    slots: Rc<Vec<HeroSlotWidgets>>,
    visible: Rc<Cell<bool>>,
    geometry: Rc<RefCell<Option<WindowGeometry>>>,
    viewmodel: Arc<RwLock<HeroPickingViewModel>>,
}

impl HeroPickingWindow {
    /// Create the Hero Picker overlay windows (starts hidden).
    pub fn new(viewmodel: Arc<RwLock<HeroPickingViewModel>>) -> Self {
        // 1. Compact interactive top bar: "Hero Picker" + [High MMR] toggle + ✕
        let header_win = Window::builder()
            .title("Hero Picker")
            .decorated(false)
            .resizable(false)
            .modal(false)
            .build();
        header_win.init_layer_shell();
        header_win.set_layer(Layer::Overlay);
        header_win.set_namespace("battlegrounds-tracker-hero-picker-bar");
        header_win.set_exclusive_zone(-1);
        header_win.set_keyboard_mode(KeyboardMode::None);
        header_win.set_anchor(Edge::Top, true);
        header_win.set_anchor(Edge::Left, true);
        header_win.set_anchor(Edge::Right, false);
        header_win.set_anchor(Edge::Bottom, false);
        header_win.add_css_class("hero-picking-window");

        let header_box = GtkBox::new(Orientation::Horizontal, 8);
        header_box.add_css_class("hero-picker-bar");

        let title_lbl = Label::new(Some(tr("Hero Picker")));
        title_lbl.add_css_class("hero-picker-title");
        header_box.append(&title_lbl);

        let high_mmr_btn = Label::new(Some(tr("High MMR")));
        high_mmr_btn.add_css_class("hero-mmr-toggle");
        header_box.append(&high_mmr_btn);

        let close_btn = Label::new(Some("✕"));
        close_btn.add_css_class("hero-close-btn");
        header_box.append(&close_btn);

        header_win.set_child(Some(&header_box));
        Self::apply_css(&header_win);
        header_win.set_visible(false);

        // 2. Four click-through stat cards floated physically above the hero portraits
        let mut slot_vec = Vec::with_capacity(MAX_HERO_SLOTS);
        for _ in 0..MAX_HERO_SLOTS {
            let win = Window::builder()
                .title("Hero Stats Badge")
                .decorated(false)
                .resizable(false)
                .modal(false)
                .build();
            win.init_layer_shell();
            win.set_layer(Layer::Overlay);
            win.set_namespace("battlegrounds-tracker-hero-slot");
            win.set_exclusive_zone(-1);
            win.set_keyboard_mode(KeyboardMode::None);
            win.set_anchor(Edge::Top, true);
            win.set_anchor(Edge::Left, true);
            win.set_anchor(Edge::Right, false);
            win.set_anchor(Edge::Bottom, false);
            win.add_css_class("hero-picking-window");

            let card_box = GtkBox::new(Orientation::Vertical, 3);
            card_box.add_css_class("hero-slot-card");

            let row1 = GtkBox::new(Orientation::Horizontal, 6);
            let tier_lbl = Label::new(Some("—"));
            tier_lbl.add_css_class("hero-tier-badge");
            let avg_lbl = Label::new(Some(tr("Loading…")));
            avg_lbl.add_css_class("hero-avg");
            avg_lbl.set_hexpand(true);
            avg_lbl.set_xalign(0.0);
            let best_lbl = Label::new(Some(tr("★ BEST")));
            best_lbl.add_css_class("hero-best-badge");
            best_lbl.set_visible(false);
            row1.append(&tier_lbl);
            row1.append(&avg_lbl);
            row1.append(&best_lbl);

            let winrate_lbl = Label::new(None);
            winrate_lbl.add_css_class("hero-metrics");
            winrate_lbl.set_xalign(0.0);

            let diff_lbl = Label::new(None);
            diff_lbl.add_css_class("hero-diff-line");
            diff_lbl.set_xalign(0.0);
            diff_lbl.set_visible(false);

            card_box.append(&row1);
            card_box.append(&winrate_lbl);
            card_box.append(&diff_lbl);

            win.set_child(Some(&card_box));
            crate::ui::layer::set_click_through(&win, true);
            win.set_visible(false);

            slot_vec.push(HeroSlotWidgets {
                win,
                card_box,
                tier_lbl,
                avg_lbl,
                best_lbl,
                winrate_lbl,
                diff_lbl,
            });
        }
        let slots = Rc::new(slot_vec);
        let visible = Rc::new(Cell::new(false));
        let geometry: Rc<RefCell<Option<WindowGeometry>>> = Rc::new(RefCell::new(None));

        // Ensure persisted bracket is normalized to All or High MMR (Top10)
        if let Ok(mut vm) = viewmodel.write() {
            vm.set_bracket(Self::normalized_bracket(user_layout::bg_hero_mmr_bracket()));
        }

        // Wire High MMR toggle click
        {
            let vm_click = Arc::clone(&viewmodel);
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                let next = if Self::is_high_mmr(user_layout::bg_hero_mmr_bracket()) {
                    MmrBracket::All
                } else {
                    MmrBracket::Top10
                };
                user_layout::set_bg_hero_mmr_bracket(next);
                if let Ok(mut vm) = vm_click.write() {
                    vm.set_bracket(next);
                }
            });
            high_mmr_btn.add_controller(click);
        }

        // Wire close button click
        {
            let vis = Rc::clone(&visible);
            let h_weak = header_win.downgrade();
            let slots_c = Rc::clone(&slots);
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                vis.set(false);
                user_layout::set_bg_hero_guide_visible(false);
                if let Some(hw) = h_weak.upgrade() {
                    hw.set_visible(false);
                }
                for slot in slots_c.iter() {
                    slot.win.set_visible(false);
                }
            });
            close_btn.add_controller(click);
        }

        // Periodic sync timer: refreshes content & physical placement when state/MMR/geometry changes
        let vm_timer = Arc::clone(&viewmodel);
        let h_weak = header_win.downgrade();
        let slots_timer = Rc::clone(&slots);
        let vis_timer = Rc::clone(&visible);
        let geom_timer = Rc::clone(&geometry);
        let btn_timer = high_mmr_btn.clone();
        let last_hash = Rc::new(Cell::new(0u64));
        let last_rev = Rc::new(Cell::new(user_layout::rev()));

        glib::timeout_add_local(Duration::from_millis(UPDATE_INTERVAL_MS), move || {
            let Some(hw) = h_weak.upgrade() else {
                return glib::ControlFlow::Break;
            };

            let rev = user_layout::rev();
            if rev != last_rev.get() {
                last_rev.set(rev);
                let target = Self::normalized_bracket(user_layout::bg_hero_mmr_bracket());
                if let Ok(mut vm) = vm_timer.write()
                    && vm.selected_bracket() != target
                {
                    vm.set_bracket(target);
                }
            }

            if !vis_timer.get() {
                if hw.is_visible() {
                    hw.set_visible(false);
                }
                for slot in slots_timer.iter() {
                    if slot.win.is_visible() {
                        slot.win.set_visible(false);
                    }
                }
                return glib::ControlFlow::Continue;
            }

            let cur_hash = Self::compute_state_hash(&vm_timer);
            if cur_hash != last_hash.get() || !hw.is_visible() {
                last_hash.set(cur_hash);
                Self::render_all(&hw, &btn_timer, &slots_timer, &vm_timer, &geom_timer);
            }

            glib::ControlFlow::Continue
        });

        Self {
            header_win,
            slots,
            visible,
            geometry,
            viewmodel,
        }
    }

    fn is_high_mmr(b: MmrBracket) -> bool {
        !matches!(b, MmrBracket::All)
    }

    fn normalized_bracket(b: MmrBracket) -> MmrBracket {
        if Self::is_high_mmr(b) {
            MmrBracket::Top10
        } else {
            MmrBracket::All
        }
    }

    /// Show the Hero Picker overlay (header bar + per-hero cards above portraits).
    pub fn show(&self) {
        self.visible.set(true);
        // Trigger immediate placement on show
        if let Ok(vm) = self.viewmodel.read()
            && vm.choice_count() > 0
        {
            self.header_win.set_visible(true);
        }
    }

    /// Hide all Hero Picker windows.
    pub fn hide(&self) {
        self.visible.set(false);
        self.header_win.set_visible(false);
        for slot in self.slots.iter() {
            slot.win.set_visible(false);
        }
    }

    /// Check if the Hero Picker is currently visible.
    pub fn is_visible(&self) -> bool {
        self.visible.get()
    }

    /// Update tracked Hearthstone window geometry and re-anchor cards above heroes.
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
        *self.geometry.borrow_mut() = Some(geom);
        if self.visible.get() {
            Self::place_all(&self.header_win, &self.slots, &self.viewmodel, &geom);
        }
    }

    fn current_geometry(stored: &RefCell<Option<WindowGeometry>>) -> Option<WindowGeometry> {
        (*stored.borrow())
            .or_else(|| GAME_GEOMETRY.lock().ok().and_then(|g| *g))
            .filter(|g| g.width >= 200 && g.height >= 200)
    }

    fn render_all(
        header_win: &Window,
        high_mmr_btn: &Label,
        slots: &[HeroSlotWidgets],
        viewmodel: &Arc<RwLock<HeroPickingViewModel>>,
        geometry: &RefCell<Option<WindowGeometry>>,
    ) {
        let Ok(vm) = viewmodel.read() else {
            return;
        };
        let choices = vm.choices();
        if choices.is_empty() {
            header_win.set_visible(false);
            for slot in slots {
                slot.win.set_visible(false);
            }
            return;
        }

        let bracket = Self::normalized_bracket(vm.selected_bracket());
        let high_on = Self::is_high_mmr(bracket);
        if high_on {
            let cutoff = vm.mmr_cutoff(MmrBracket::Top10);
            let txt = match cutoff {
                Some(mmr) if mmr >= 1000 => trf("★ High MMR ({}k+)", &[&format!("{:.1}", mmr as f64 / 1000.0)]),
                _ => tr("★ High MMR").to_string(),
            };
            high_mmr_btn.set_text(&txt);
            high_mmr_btn.add_css_class("active");
        } else {
            high_mmr_btn.set_text(tr("High MMR"));
            high_mmr_btn.remove_css_class("active");
        }

        // Find the single best hero index (lowest avg placement in active bracket)
        let best_idx: Option<usize> = if choices.len() > 1 {
            choices
                .iter()
                .enumerate()
                .filter_map(|(i, c)| {
                    c.multi_stats
                        .as_ref()
                        .and_then(|m| m.get(bracket))
                        .map(|s| (i, s.avg_placement))
                        .or_else(|| c.stats.as_ref().map(|s| (i, s.avg_placement)))
                })
                .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(i, _)| i)
        } else {
            None
        };

        let loading = vm.loading_state() == LoadingState::Loading;
        for (i, slot) in slots.iter().enumerate() {
            if i >= choices.len() {
                slot.win.set_visible(false);
                continue;
            }
            Self::populate_slot(slot, &choices[i], bracket, best_idx == Some(i), loading);
        }

        drop(vm);

        if let Some(geom) = Self::current_geometry(geometry) {
            Self::place_all(header_win, slots, viewmodel, &geom);
        } else {
            header_win.set_visible(true);
        }
    }

    fn populate_slot(
        slot: &HeroSlotWidgets,
        choice: &HeroChoiceDisplay,
        bracket: MmrBracket,
        is_best: bool,
        loading: bool,
    ) {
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
        slot.diff_lbl.remove_css_class("diff-up");
        slot.diff_lbl.remove_css_class("diff-down");
        slot.diff_lbl.set_visible(false);

        let active_stat = choice.multi_stats.as_ref().and_then(|m| m.get(bracket));
        if let Some(stat) = active_stat {
            slot.tier_lbl.set_text(&stat.tier_letter().to_string());
            slot.tier_lbl.add_css_class(stat.tier_css_class());
            slot.tier_lbl.set_visible(true);

            let avg_txt = if stat.is_low_sample() {
                trf("Avg {}*", &[&format!("{:.2}", stat.avg_placement)])
            } else {
                trf("Avg {}", &[&format!("{:.2}", stat.avg_placement)])
            };
            slot.avg_lbl.set_text(&avg_txt);
            if stat.avg_placement <= 3.90 {
                slot.avg_lbl.add_css_class("avg-good");
            } else if stat.avg_placement >= 4.25 {
                slot.avg_lbl.add_css_class("avg-bad");
            }

            slot.winrate_lbl.set_text(&trf(
                "Top 4: {}%  ·  1st: {}%",
                &[&format!("{:.0}", stat.top4_rate), &format!("{:.0}", stat.win_rate_1st)],
            ));
            slot.winrate_lbl.set_visible(true);

            // Only show High-MMR callout when it differs meaningfully (>= 0.15 placement)
            if let Some(ref multi) = choice.multi_stats
                && let Some((_, cmp)) = multi.comparison_for(bracket)
            {
                let delta = if bracket == MmrBracket::All {
                    stat.avg_placement - cmp.avg_placement
                } else {
                    cmp.avg_placement - stat.avg_placement
                };
                if bracket == MmrBracket::All && delta >= 0.15 {
                    slot.diff_lbl
                        .set_text(&format!("▲ High MMR: [{}] {:.2}", cmp.tier_letter(), cmp.avg_placement));
                    slot.diff_lbl.add_css_class("diff-up");
                    slot.diff_lbl.set_visible(true);
                } else if bracket == MmrBracket::All && delta <= -0.15 {
                    slot.diff_lbl
                        .set_text(&format!("▼ High MMR: [{}] {:.2}", cmp.tier_letter(), cmp.avg_placement));
                    slot.diff_lbl.add_css_class("diff-down");
                    slot.diff_lbl.set_visible(true);
                } else if bracket != MmrBracket::All && delta.abs() >= 0.15 {
                    slot.diff_lbl
                        .set_text(&format!("All MMR: [{}] {:.2}", cmp.tier_letter(), cmp.avg_placement));
                    slot.diff_lbl.set_visible(true);
                }
            }
        } else if let Some(ref stats) = choice.stats {
            slot.tier_lbl.set_text(&stats.tier_letter().to_string());
            slot.tier_lbl.add_css_class(stats.tier_css_class());
            slot.tier_lbl.set_visible(true);
            slot.avg_lbl
                .set_text(&format!("Avg {:.2}", stats.avg_placement));
            slot.winrate_lbl
                .set_text(&format!("Pick: {}", stats.pick_rate_str()));
            slot.winrate_lbl.set_visible(true);
        } else if loading {
            slot.tier_lbl.set_visible(false);
            slot.avg_lbl.set_text(tr("Loading…"));
            slot.winrate_lbl.set_visible(false);
        } else {
            slot.tier_lbl.set_visible(false);
            slot.avg_lbl.set_text(&choice.name);
            slot.winrate_lbl.set_text(tr("No patch data yet"));
            slot.winrate_lbl.set_visible(true);
        }
    }

    /// Position the top bar and each offered hero's stat card physically above
    /// Hearthstone's Battlegrounds Hero Selection portraits.
    fn place_all(
        header_win: &Window,
        slots: &[HeroSlotWidgets],
        viewmodel: &Arc<RwLock<HeroPickingViewModel>>,
        game: &WindowGeometry,
    ) {
        let count = viewmodel
            .read()
            .map(|vm| vm.choice_count())
            .unwrap_or(0)
            .min(slots.len());
        if count == 0 {
            header_win.set_visible(false);
            for slot in slots {
                slot.win.set_visible(false);
            }
            return;
        }

        // Convert game width into 1080p-scaled virtual coordinates so cards stay
        // centered over Hearthstone's 16:9 playfield on any monitor / aspect ratio.
        let game_w_1080 = (game.width as f64) * (1080.0 / (game.height.max(1) as f64));
        let cx = game_w_1080 * 0.5;

        // 1. Compact header pill centered near top above the hero banner
        let header_w_est = 250.0;
        let hx = (cx - header_w_est * 0.5).max(16.0);
        game_anchor::place(header_win, game, GameAnchor::TopLeft { x: hx, y: 52.0 });
        if !header_win.is_visible() {
            header_win.set_visible(true);
        }
        game_anchor::refit(header_win);

        // 2. Hero stat cards directly above the 2, 3, or 4 hero portraits
        // Hearthstone BG hero selection layout (1080p reference):
        // - 4 heroes: evenly spaced around center, pitch ~272px, portrait tops ~y=290
        // - 2 heroes: centered pair, pitch ~320px, portrait tops ~y=290
        let (pitch, badge_w, badge_y) = match count {
            1 => (0.0, 214.0, 112.0),
            2 => (320.0, 214.0, 198.0),
            3 => (295.0, 214.0, 198.0),
            _ => (272.0, 210.0, 198.0),
        };

        for (i, slot) in slots.iter().enumerate() {
            if i >= count {
                if slot.win.is_visible() {
                    slot.win.set_visible(false);
                }
                continue;
            }
            slot.card_box.set_size_request(badge_w as i32, -1);
            let offset_from_center = (i as f64) - (count as f64 - 1.0) * 0.5;
            let card_cx = cx + offset_from_center * pitch;
            let x = (card_cx - badge_w * 0.5).max(8.0);
            game_anchor::place(&slot.win, game, GameAnchor::TopLeft { x, y: badge_y });
            if !slot.win.is_visible() {
                slot.win.set_visible(true);
            }
            game_anchor::refit(&slot.win);
        }
    }

    fn compute_state_hash(viewmodel: &Arc<RwLock<HeroPickingViewModel>>) -> u64 {
        let Ok(vm) = viewmodel.read() else {
            return 0;
        };
        let mut hash: u64 = 17;
        hash = hash.wrapping_mul(31).wrapping_add(vm.choice_count() as u64);
        hash = hash
            .wrapping_mul(31)
            .wrapping_add(vm.loading_state() as u64);
        hash = hash
            .wrapping_mul(31)
            .wrapping_add(vm.selected_bracket().percentile() as u64);
        for c in vm.choices() {
            hash = hash.wrapping_mul(31).wrapping_add(c.entity_id as u64);
            if let Some(ref s) = c.stats {
                hash = hash.wrapping_mul(31).wrapping_add(s.tier as u64);
                hash = hash
                    .wrapping_mul(31)
                    .wrapping_add((s.avg_placement * 100.0) as u64);
            }
            if let Some(ref m) = c.multi_stats {
                hash = hash.wrapping_mul(31).wrapping_add(m.brackets.len() as u64);
            }
        }
        hash
    }

    fn apply_css(window: &Window) {
        let css = CssProvider::new();
        css.load_from_string(
            r#"
            .hero-picking-window {
                background-color: transparent;
            }

            .hero-picker-bar {
                background-color: rgba(22, 18, 14, 0.94);
                border: 1px solid rgba(148, 122, 82, 0.56);
                border-radius: 9px;
                padding: 5px 10px;
            }

            .hero-picker-title {
                color: #e5bc5b;
                font-weight: bold;
                font-size: 11px;
                letter-spacing: 0.3px;
            }

            .hero-mmr-toggle {
                font-size: 10px;
                font-weight: bold;
                color: #cfc3af;
                background-color: rgba(42, 35, 27, 0.92);
                border: 1px solid rgba(148, 122, 82, 0.42);
                border-radius: 6px;
                padding: 2px 10px;
                transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
            }

            .hero-mmr-toggle:hover {
                background-color: rgba(62, 52, 39, 0.96);
                border-color: rgba(229, 188, 91, 0.65);
                color: #f2eadc;
            }

            .hero-mmr-toggle.active {
                background-color: rgba(74, 124, 77, 0.50);
                border-color: #7bc47f;
                color: #ffffff;
            }

            .hero-close-btn {
                font-size: 10px;
                font-weight: bold;
                color: #cfc3af;
                padding: 1px 6px;
                border-radius: 5px;
                background-color: rgba(148, 122, 82, 0.16);
                border: 1px solid rgba(148, 122, 82, 0.38);
                transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
            }

            .hero-close-btn:hover {
                background-color: rgba(181, 134, 48, 0.38);
                border-color: #e5bc5b;
                color: #fff6e6;
            }

            .hero-slot-card {
                background-color: rgba(22, 18, 14, 0.94);
                border: 1px solid rgba(148, 122, 82, 0.56);
                border-radius: 9px;
                padding: 7px 10px;
            }

            .hero-slot-card.best {
                border-color: #e5bc5b;
                background-color: rgba(38, 31, 22, 0.96);
            }

            .hero-tier-badge {
                font-weight: bold;
                font-size: 11px;
                font-family: monospace;
                padding: 1px 7px;
                border-radius: 4px;
                background-color: rgba(18, 15, 11, 0.90);
                border: 1px solid currentColor;
            }

            .tier-s { color: #e5bc5b; }
            .tier-a { color: #7bc47f; }
            .tier-b { color: #7db4cf; }
            .tier-c { color: #d9a062; }
            .tier-d { color: #e07668; }

            .hero-avg {
                color: #f2eadc;
                font-weight: bold;
                font-size: 12px;
                font-family: monospace;
                font-feature-settings: "tnum" 1;
            }

            .hero-avg.avg-good { color: #7bc47f; }
            .hero-avg.avg-bad  { color: #e07668; }

            .hero-best-badge {
                font-size: 8.8px;
                font-weight: bold;
                color: #17130f;
                background-color: #e5bc5b;
                border-radius: 4px;
                padding: 1px 5px;
            }

            .hero-metrics {
                color: #cfc3af;
                font-size: 10.5px;
                font-feature-settings: "tnum" 1;
            }

            .hero-diff-line {
                color: #aca08c;
                font-size: 9.5px;
                font-weight: bold;
                font-feature-settings: "tnum" 1;
            }

            .hero-diff-line.diff-up   { color: #7bc47f; }
            .hero-diff-line.diff-down { color: #d9a062; }
            "#,
        );

        let display = WidgetExt::display(window);
        gtk4::style_context_add_provider_for_display(
            &display,
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
