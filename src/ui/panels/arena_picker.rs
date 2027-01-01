//! Arena Draft Card & Hero Picker overlay — floats live tier, synergy-adjusted
//! winrate, and hover synergy breakdowns directly above each of the 3 offered
//! Heroes, Legendary Buckets, or Cards on Hearthstone's Arena Draft screen
//! (both Classic Arena and Underground Arena).
//!
//! Driven by live Mono memory (`DraftDisplay.s_instance` + `DraftManager` via
//! [`crate::services::hs_memory::arena_draft_view`]), current-patch Firestone
//! Arena stats ([`crate::services::arena_stats::ArenaStatsService`]), and our
//! local card-metadata synergy engine ([`crate::services::arena_synergy`]).

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, CssProvider, EventControllerMotion, GestureClick, Label, Orientation, Window,
};

use crate::data::cards::{card_meta_for_id, card_name_for_id};
use crate::i18n::{tr, trf};
use crate::services::arena_stats::{
    ARENA_STATS_REV, ArenaMode, ArenaStatsService, class_slug_from_hero_id,
};
use crate::services::arena_synergy::{self, SynergyLink, SynergyReport};
use crate::services::hs_memory::{self, ArenaDraftSnapshot, ArenaDraftStep, VIEW_REV};
use crate::services::mmr::GAME_GEOMETRY;
use crate::services::x11_geometry::WindowGeometry;
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use crate::ui::panels::game_anchor::{self, GameAnchor};
use crate::ui::user_layout;

const UPDATE_INTERVAL_MS: u64 = 200;
const MAX_SLOTS: usize = 3;

struct ArenaSlotWidgets {
    win: Window,
    card_box: GtkBox,
    row0: GtkBox,
    name_lbl: Label,
    chip_lbl: Label,
    tier_lbl: Label,
    wr_lbl: Label,
    delta_lbl: Label,
    best_lbl: Label,
    detail_lbl: Label,
    links: Rc<RefCell<Vec<SynergyLink>>>,
    anchor_1080: Rc<Cell<(f64, f64)>>,
}

/// Self-contained Arena Draft floating overlay manager.
pub struct ArenaPickerPanel {
    header_win: Window,
    title_lbl: Label,
    mode_lbl: Label,
    synergy_win: Window,
    synergy_list: GtkBox,
    cut_win: Window,
    cut_title_lbl: Label,
    cut_sub_lbl: Label,
    cut_list: GtkBox,
    slots: Vec<ArenaSlotWidgets>,
    last_sig: Cell<u64>,
    dismissed_key: Rc<RefCell<Option<String>>>,
    placed_geom: Cell<Option<(i32, i32, u32, u32)>>,
}

impl ArenaPickerPanel {
    /// Create the Arena Picker overlay windows (starts hidden, polls live draft state).
    pub fn new() -> Rc<Self> {
        let header_win = Window::builder()
            .title("Arena Draft Helper")
            .decorated(false)
            .resizable(false)
            .modal(false)
            .build();
        header_win.init_layer_shell();
        header_win.set_layer(Layer::Overlay);
        header_win.set_namespace("penguinstone-arena-picker-bar");
        header_win.set_exclusive_zone(-1);
        header_win.set_keyboard_mode(KeyboardMode::None);
        header_win.set_anchor(Edge::Top, true);
        header_win.set_anchor(Edge::Left, true);
        header_win.set_anchor(Edge::Right, false);
        header_win.set_anchor(Edge::Bottom, false);
        header_win.add_css_class("ar-overlay-window");

        let header_box = GtkBox::new(Orientation::Horizontal, 8);
        header_box.add_css_class("ar-bar");

        let title_lbl = Label::new(Some(tr("Arena Draft")));
        title_lbl.add_css_class("ar-title");
        header_box.append(&title_lbl);

        let mode_lbl = Label::new(None);
        mode_lbl.add_css_class("ar-mode-pill");
        mode_lbl.set_visible(false);
        header_box.append(&mode_lbl);

        let close_btn = Label::new(Some("✕"));
        close_btn.add_css_class("ar-close-btn");
        header_box.append(&close_btn);

        header_win.set_child(Some(&header_box));
        Self::apply_css(&header_win);
        header_win.set_visible(false);

        // Shared click-through hover popup listing 1-3 deck synergy / anti-synergy cards
        let synergy_win = Window::builder()
            .title("Arena Synergy")
            .decorated(false)
            .resizable(false)
            .modal(false)
            .build();
        synergy_win.init_layer_shell();
        synergy_win.set_layer(Layer::Overlay);
        synergy_win.set_namespace("penguinstone-arena-synergy-popup");
        synergy_win.set_exclusive_zone(-1);
        synergy_win.set_keyboard_mode(KeyboardMode::None);
        synergy_win.set_anchor(Edge::Top, true);
        synergy_win.set_anchor(Edge::Left, true);
        synergy_win.set_anchor(Edge::Right, false);
        synergy_win.set_anchor(Edge::Bottom, false);
        synergy_win.add_css_class("ar-overlay-window");

        let synergy_list = GtkBox::new(Orientation::Vertical, 4);
        synergy_list.add_css_class("ar-syn-popup");
        synergy_win.set_child(Some(&synergy_list));
        crate::ui::layer::set_click_through(&synergy_win, true);
        synergy_win.set_visible(false);

        // Underground Arena Redraft Cut-5 helper panel (floats beside the right-side decklist)
        let cut_win = Window::builder()
            .title("Arena Redraft Cut")
            .decorated(false)
            .resizable(false)
            .modal(false)
            .build();
        cut_win.init_layer_shell();
        cut_win.set_layer(Layer::Overlay);
        cut_win.set_namespace("penguinstone-arena-redraft-cut");
        cut_win.set_exclusive_zone(-1);
        cut_win.set_keyboard_mode(KeyboardMode::None);
        cut_win.set_anchor(Edge::Top, true);
        cut_win.set_anchor(Edge::Right, true);
        cut_win.set_anchor(Edge::Left, false);
        cut_win.set_anchor(Edge::Bottom, false);
        cut_win.add_css_class("ar-overlay-window");

        let cut_outer = GtkBox::new(Orientation::Vertical, 6);
        cut_outer.add_css_class("ar-cut-panel");

        let cut_hdr = GtkBox::new(Orientation::Horizontal, 8);
        let cut_title_lbl = Label::new(Some(tr("CUT 5 CARDS")));
        cut_title_lbl.add_css_class("ar-cut-title");
        cut_title_lbl.set_hexpand(true);
        cut_title_lbl.set_xalign(0.0);
        let cut_close_btn = Label::new(Some("✕"));
        cut_close_btn.add_css_class("ar-close-btn");
        cut_hdr.append(&cut_title_lbl);
        cut_hdr.append(&cut_close_btn);

        let cut_sub_lbl = Label::new(Some(tr("Lowest Deck WR — cut indented cards")));
        cut_sub_lbl.add_css_class("ar-cut-sub");
        cut_sub_lbl.set_xalign(0.0);

        let cut_list = GtkBox::new(Orientation::Vertical, 4);
        cut_outer.append(&cut_hdr);
        cut_outer.append(&cut_sub_lbl);
        cut_outer.append(&cut_list);

        cut_win.set_child(Some(&cut_outer));
        cut_win.set_visible(false);

        let mut slots = Vec::with_capacity(MAX_SLOTS);
        for _ in 0..MAX_SLOTS {
            let win = Window::builder()
                .title("Arena Choice Stats")
                .decorated(false)
                .resizable(false)
                .modal(false)
                .build();
            win.init_layer_shell();
            win.set_layer(Layer::Overlay);
            win.set_namespace("penguinstone-arena-picker-slot");
            win.set_exclusive_zone(-1);
            win.set_keyboard_mode(KeyboardMode::None);
            win.set_anchor(Edge::Top, true);
            win.set_anchor(Edge::Left, true);
            win.set_anchor(Edge::Right, false);
            win.set_anchor(Edge::Bottom, false);
            win.add_css_class("ar-overlay-window");

            let card_box = GtkBox::new(Orientation::Vertical, 3);
            card_box.add_css_class("ar-slot-card");

            let row0 = GtkBox::new(Orientation::Horizontal, 5);
            let name_lbl = Label::new(None);
            name_lbl.add_css_class("ar-card-name");
            name_lbl.set_hexpand(true);
            name_lbl.set_xalign(0.0);
            name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            name_lbl.set_max_width_chars(20);
            let chip_lbl = Label::new(None);
            chip_lbl.add_css_class("ar-chip");
            chip_lbl.set_visible(false);
            row0.append(&name_lbl);
            row0.append(&chip_lbl);

            let row1 = GtkBox::new(Orientation::Horizontal, 5);
            let tier_lbl = Label::new(Some("—"));
            tier_lbl.add_css_class("ar-tier-badge");
            let wr_lbl = Label::new(Some(tr("Loading…")));
            wr_lbl.add_css_class("ar-wr");
            wr_lbl.set_xalign(0.0);
            let delta_lbl = Label::new(None);
            delta_lbl.add_css_class("ar-delta");
            delta_lbl.set_visible(false);
            let spacer = GtkBox::new(Orientation::Horizontal, 0);
            spacer.set_hexpand(true);
            let best_lbl = Label::new(Some(tr("★ BEST")));
            best_lbl.add_css_class("ar-best-badge");
            best_lbl.set_visible(false);
            row1.append(&tier_lbl);
            row1.append(&wr_lbl);
            row1.append(&delta_lbl);
            row1.append(&spacer);
            row1.append(&best_lbl);

            let detail_lbl = Label::new(None);
            detail_lbl.add_css_class("ar-detail");
            detail_lbl.set_xalign(0.0);

            card_box.append(&row0);
            card_box.append(&row1);
            card_box.append(&detail_lbl);

            win.set_child(Some(&card_box));
            crate::ui::layer::set_click_through(&win, true);
            win.set_visible(false);

            let links: Rc<RefCell<Vec<SynergyLink>>> = Rc::new(RefCell::new(Vec::new()));
            let anchor_1080 = Rc::new(Cell::new((0.0f64, 0.0f64)));

            // Hover over stat pill -> show 1-3 card synergy / anti-synergy popup directly above it
            let motion = EventControllerMotion::new();
            {
                let links_c = Rc::clone(&links);
                let anchor_c = Rc::clone(&anchor_1080);
                let syn_win = synergy_win.clone();
                let syn_list = synergy_list.clone();
                motion.connect_enter(move |_, _, _| {
                    let items = links_c.borrow();
                    if items.is_empty() {
                        syn_win.set_visible(false);
                        return;
                    }
                    let Some(geom) = GAME_GEOMETRY.lock().ok().and_then(|g| *g) else {
                        return;
                    };
                    populate_synergy_popup(&syn_list, &items);
                    let (cx, card_top_y) = anchor_c.get();
                    let est_w = 228.0;
                    let est_h = 26.0 + (items.len() as f64) * 22.0;
                    let px = (cx - est_w * 0.5).max(12.0);
                    let py = (card_top_y - est_h - 8.0).max(8.0);
                    syn_win.set_opacity(user_layout::overlay_opacity());
                    game_anchor::place(&syn_win, &geom, GameAnchor::TopLeft { x: px, y: py });
                    game_anchor::refit(&syn_win);
                });
            }
            {
                let syn_win = synergy_win.clone();
                motion.connect_leave(move |_| {
                    syn_win.set_visible(false);
                });
            }
            card_box.add_controller(motion);

            slots.push(ArenaSlotWidgets {
                win,
                card_box,
                row0,
                name_lbl,
                chip_lbl,
                tier_lbl,
                wr_lbl,
                delta_lbl,
                best_lbl,
                detail_lbl,
                links,
                anchor_1080,
            });
        }

        let dismissed_key: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

        let panel = Rc::new(Self {
            header_win,
            title_lbl,
            mode_lbl,
            synergy_win,
            synergy_list,
            cut_win,
            cut_title_lbl,
            cut_sub_lbl,
            cut_list,
            slots,
            last_sig: Cell::new(0),
            dismissed_key: Rc::clone(&dismissed_key),
            placed_geom: Cell::new(None),
        });

        // Wire close buttons (hides only for the current draft offer / cut count)
        for btn in [close_btn, cut_close_btn] {
            let weak = Rc::downgrade(&panel);
            let dk = Rc::clone(&dismissed_key);
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                if let Some(snap) = hs_memory::arena_draft_view() {
                    *dk.borrow_mut() = Some(draft_offer_key(&snap));
                }
                if let Some(p) = weak.upgrade() {
                    p.hide_all();
                }
            });
            btn.add_controller(click);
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
        if self.synergy_win.is_visible() {
            self.synergy_win.set_visible(false);
        }
        if self.cut_win.is_visible() {
            self.cut_win.set_visible(false);
        }
        for s in &self.slots {
            if s.win.is_visible() {
                s.win.set_visible(false);
            }
        }
    }

    fn tick(&self) {
        let opacity = user_layout::overlay_opacity();
        self.header_win.set_opacity(opacity);
        self.synergy_win.set_opacity(opacity);
        self.cut_win.set_opacity(opacity);
        for s in &self.slots {
            s.win.set_opacity(opacity);
        }

        if !user_layout::arena_picker_visible() {
            self.hide_all();
            self.last_sig.set(0);
            return;
        }

        let Some(snap) = hs_memory::arena_draft_view() else {
            self.hide_all();
            self.last_sig.set(0);
            *self.dismissed_key.borrow_mut() = None;
            return;
        };

        let key = draft_offer_key(&snap);
        if self.dismissed_key.borrow().as_deref() == Some(key.as_str()) {
            self.hide_all();
            return;
        }

        let geom = GAME_GEOMETRY.lock().ok().and_then(|g| *g);
        let Some(geom) = geom.filter(|g| g.width >= 320 && g.height >= 240) else {
            self.hide_all();
            return;
        };

        let gkey = Some((geom.x, geom.y, geom.width, geom.height));
        let mut h = DefaultHasher::new();
        VIEW_REV.load(Ordering::Relaxed).hash(&mut h);
        ARENA_STATS_REV.load(Ordering::Relaxed).hash(&mut h);
        user_layout::rev().hash(&mut h);
        key.hash(&mut h);
        gkey.hash(&mut h);
        let sig = h.finish();

        if sig == self.last_sig.get() && gkey == self.placed_geom.get() {
            return;
        }
        self.last_sig.set(sig);
        self.placed_geom.set(gkey);

        // Hide stale hover tooltip whenever offers change
        self.synergy_win.set_visible(false);
        let _ = &self.synergy_list;
        self.render_and_place(&snap, &geom);
    }

    fn render_and_place(&self, snap: &ArenaDraftSnapshot, geom: &WindowGeometry) {
        if snap.step == ArenaDraftStep::RedraftCut {
            if user_layout::arena_redraft_cut_visible() {
                self.render_redraft_cut(snap, geom);
            } else {
                self.hide_all();
            }
            return;
        }
        if self.cut_win.is_visible() {
            self.cut_win.set_visible(false);
        }

        let stats_svc = ArenaStatsService::global();
        let mode = ArenaMode::from_underground(snap.underground);
        let count = snap.options.len().min(MAX_SLOTS);

        // Header bar text
        let header_title = match snap.step {
            ArenaDraftStep::Hero => tr("Arena Hero Pick").to_string(),
            ArenaDraftStep::HeroPower => tr("Arena Hero Power").to_string(),
            ArenaDraftStep::RedraftCut => tr("Arena Redraft").to_string(),
            ArenaDraftStep::Card => {
                if snap.redrafting {
                    tr("Arena Redraft").to_string()
                } else if snap.pick_number > 0 {
                    trf("Arena Draft · Pick {}/30", &[&snap.pick_number])
                } else {
                    tr("Arena Draft").to_string()
                }
            }
        };
        self.title_lbl.set_text(&header_title);
        if snap.underground {
            self.mode_lbl.set_text(tr("Underground"));
            self.mode_lbl.set_visible(true);
        } else {
            self.mode_lbl.set_visible(false);
        }

        let class_slug = snap
            .hero_card_id
            .as_deref()
            .and_then(class_slug_from_hero_id);

        let mut best_idx: Option<usize> = None;
        let mut best_score = f64::NEG_INFINITY;

        enum Resolved {
            Hero(Option<crate::services::arena_stats::ArenaClassStat>),
            Card(
                Option<crate::services::arena_stats::ArenaCardStat>,
                SynergyReport,
            ),
        }

        let mut resolved = Vec::with_capacity(count);
        for (i, opt) in snap.options.iter().take(count).enumerate() {
            match snap.step {
                ArenaDraftStep::Hero => {
                    let st = stats_svc.lookup_hero(mode, &opt.card_id);
                    if let Some(ref s) = st
                        && s.winrate_pct > best_score
                    {
                        best_score = s.winrate_pct;
                        best_idx = Some(i);
                    }
                    resolved.push(Resolved::Hero(st));
                }
                ArenaDraftStep::Card | ArenaDraftStep::HeroPower | ArenaDraftStep::RedraftCut => {
                    let st = stats_svc.lookup_card(
                        mode,
                        class_slug,
                        &opt.card_id,
                        &opt.package_card_ids,
                    );
                    let syn = if user_layout::arena_synergy_visible() {
                        arena_synergy::evaluate_against_deck(
                            &opt.card_id,
                            &opt.package_card_ids,
                            &snap.drafted_deck,
                        )
                    } else {
                        SynergyReport::default()
                    };
                    if let Some(ref s) = st {
                        // Rank strictly by real Deck WR (never distorted by guessed synergy math)
                        let sc = s.deck_winrate_pct;
                        if sc > best_score {
                            best_score = sc;
                            best_idx = Some(i);
                        }
                    }
                    resolved.push(Resolved::Card(st, syn));
                }
            }
        }

        for (i, slot) in self.slots.iter().enumerate() {
            if i >= count {
                slot.win.set_visible(false);
                slot.links.borrow_mut().clear();
                continue;
            }
            let opt = &snap.options[i];
            let is_best = best_idx == Some(i) && count > 1;

            for cls in ["tier-s", "tier-a", "tier-b", "tier-c", "tier-d", "tier-none"] {
                slot.tier_lbl.remove_css_class(cls);
            }
            slot.delta_lbl.remove_css_class("syn-pos");
            slot.delta_lbl.remove_css_class("syn-neg");
            if is_best {
                slot.card_box.add_css_class("best-choice");
            } else {
                slot.card_box.remove_css_class("best-choice");
            }
            slot.best_lbl.set_visible(is_best);

            match &resolved[i] {
                Resolved::Hero(Some(st)) => {
                    let cls_name = class_slug_from_hero_id(&opt.card_id)
                        .map(pretty_class_name)
                        .unwrap_or_else(|| opt.card_id.clone());
                    slot.name_lbl.set_text(&cls_name);
                    slot.chip_lbl.set_visible(false);
                    slot.row0.set_visible(true);
                    slot.tier_lbl.set_text(&st.tier_letter().to_string());
                    slot.tier_lbl.add_css_class(st.tier_css_class());
                    slot.wr_lbl.set_text(&format!("{:.1}%", st.winrate_pct));
                    slot.delta_lbl.set_visible(false);
                    slot.detail_lbl
                        .set_text(&trf("#{} of {}", &[&st.rank, &st.total_classes]));
                    slot.detail_lbl.set_visible(true);
                    slot.links.borrow_mut().clear();
                    crate::ui::layer::set_click_through(&slot.win, true);
                }
                Resolved::Hero(None) => {
                    let cls_name = class_slug_from_hero_id(&opt.card_id)
                        .map(pretty_class_name)
                        .unwrap_or_else(|| opt.card_id.clone());
                    slot.name_lbl.set_text(&cls_name);
                    slot.chip_lbl.set_visible(false);
                    slot.row0.set_visible(true);
                    slot.tier_lbl.set_text("—");
                    slot.tier_lbl.add_css_class("tier-none");
                    slot.wr_lbl.set_text(tr("Loading…"));
                    slot.delta_lbl.set_visible(false);
                    slot.detail_lbl.set_visible(false);
                    slot.links.borrow_mut().clear();
                    crate::ui::layer::set_click_through(&slot.win, true);
                }
                Resolved::Card(Some(st), syn) => {
                    let cname =
                        card_name_for_id(&opt.card_id).unwrap_or_else(|| opt.card_id.clone());
                    slot.name_lbl.set_text(&cname);
                    if !opt.package_card_ids.is_empty() {
                        slot.chip_lbl
                            .set_text(&format!("+{}", opt.package_card_ids.len()));
                        slot.chip_lbl.set_visible(true);
                    } else {
                        slot.chip_lbl.set_visible(false);
                    }
                    slot.row0.set_visible(true);
                    slot.tier_lbl.set_text(&st.tier_letter().to_string());
                    slot.tier_lbl.add_css_class(st.tier_css_class());

                    // Always display the true, unmodified Deck WR; show only a subtle
                    // indicator badge (`⚠` for hard deck conflict, `✦N` for strict synergies)
                    // so the player knows hovering reveals the 1-3 linked deck cards.
                    slot.wr_lbl.set_text(&format!("{:.1}%", st.deck_winrate_pct));
                    if syn.has_negative() {
                        slot.delta_lbl.set_text("⚠");
                        slot.delta_lbl.add_css_class("syn-neg");
                        slot.delta_lbl.set_visible(true);
                    } else if !syn.links.is_empty() {
                        slot.delta_lbl.set_text(&format!("✦{}", syn.links.len()));
                        slot.delta_lbl.add_css_class("syn-pos");
                        slot.delta_lbl.set_visible(true);
                    } else {
                        slot.delta_lbl.set_visible(false);
                    }
                    slot.detail_lbl.set_visible(false);

                    let has_links = !syn.links.is_empty();
                    *slot.links.borrow_mut() = syn.links.clone();
                    // Enable hover ONLY when there are synergy cards to inspect; cards sit below
                    // the pill so clicking the Hearthstone card itself is never obstructed.
                    crate::ui::layer::set_click_through(&slot.win, !has_links);
                }
                Resolved::Card(None, syn) => {
                    let cname =
                        card_name_for_id(&opt.card_id).unwrap_or_else(|| opt.card_id.clone());
                    slot.name_lbl.set_text(&cname);
                    slot.chip_lbl.set_visible(false);
                    slot.row0.set_visible(true);
                    slot.tier_lbl.set_text("—");
                    slot.tier_lbl.add_css_class("tier-none");
                    slot.wr_lbl.set_text(tr("No data"));
                    slot.delta_lbl.set_visible(false);
                    slot.detail_lbl.set_visible(false);

                    let has_links = !syn.links.is_empty();
                    *slot.links.borrow_mut() = syn.links.clone();
                    crate::ui::layer::set_click_through(&slot.win, !has_links);
                }
            }
        }

        // Compute 1080p-normalized positions matching Hearthstone's Arena Draft screen:
        // Hearthstone centers a 16:9 playfield (`1920 x 1080`) inside wider windows.
        let game_w_1080 = (geom.width as f64) * (1080.0 / (geom.height.max(1) as f64));
        let playfield_left = ((game_w_1080 - 1920.0) * 0.5).max(0.0);
        let playfield_w = game_w_1080.min(1920.0);

        let (centers, card_y, header_cx, header_y) = match snap.step {
            ArenaDraftStep::Hero => (
                // 3 Hero portraits (wider spacing: 0.173)
                [0.245, 0.418, 0.591],
                148.0,
                0.418,
                38.0,
            ),
            ArenaDraftStep::Card | ArenaDraftStep::HeroPower | ArenaDraftStep::RedraftCut => (
                // 3 Draft cards (tighter spacing: 0.143, measured directly from live Arena screen)
                [0.267, 0.410, 0.553],
                158.0,
                0.410,
                38.0,
            ),
        };

        let header_w_est = 220.0;
        let hx = (playfield_left + playfield_w * header_cx - header_w_est * 0.5).max(16.0);
        game_anchor::place(&self.header_win, geom, GameAnchor::TopLeft { x: hx, y: header_y });
        if !self.header_win.is_visible() {
            game_anchor::refit(&self.header_win);
        }

        for (i, slot) in self.slots.iter().enumerate().take(count) {
            let card_w = if slot.win.width() > 40 {
                f64::from(slot.win.width()).clamp(170.0, 240.0)
            } else {
                196.0
            };
            let cx = playfield_left + playfield_w * centers[i];
            slot.anchor_1080.set((cx, card_y));
            let sx = (cx - card_w * 0.5).max(12.0);
            game_anchor::place(&slot.win, geom, GameAnchor::TopLeft { x: sx, y: card_y });
            game_anchor::refit(&slot.win);
        }
    }

    fn render_redraft_cut(&self, snap: &ArenaDraftSnapshot, geom: &WindowGeometry) {
        if self.header_win.is_visible() {
            self.header_win.set_visible(false);
        }
        if self.synergy_win.is_visible() {
            self.synergy_win.set_visible(false);
        }
        for s in &self.slots {
            if s.win.is_visible() {
                s.win.set_visible(false);
            }
        }

        let to_cut = snap.drafted_deck.len().saturating_sub(30);
        if to_cut == 0 {
            self.cut_win.set_visible(false);
            return;
        }

        let title = if to_cut == 1 {
            tr("CUT 1 CARD").to_string()
        } else {
            trf("CUT {} CARDS", &[&to_cut])
        };
        self.cut_title_lbl.set_text(&title);
        self.cut_sub_lbl.set_text(&trf(
            "{} cards in deck · lowest Deck WR",
            &[&snap.drafted_deck.len()],
        ));

        let stats_svc = ArenaStatsService::global();
        let mode = ArenaMode::from_underground(snap.underground);
        let class_slug = snap
            .hero_card_id
            .as_deref()
            .and_then(class_slug_from_hero_id);

        // Count copies per unique card_id in the drafted deck
        let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for cid in &snap.drafted_deck {
            *counts.entry(cid.as_str()).or_insert(0) += 1;
        }

        struct CutCandidate {
            name: String,
            cost: i32,
            copies: usize,
            wr: Option<f64>,
            tier_letter: char,
            tier_css: &'static str,
        }

        let mut rows: Vec<CutCandidate> = counts
            .into_iter()
            .map(|(cid, copies)| {
                let meta = card_meta_for_id(cid);
                let name = card_name_for_id(cid).unwrap_or_else(|| cid.to_string());
                let cost = meta.as_ref().and_then(|m| m.cost).unwrap_or(0);
                let st = stats_svc.lookup_card(mode, class_slug, cid, &[]);
                let (wr, tier_letter, tier_css) = match st {
                    Some(s) => (Some(s.deck_winrate_pct), s.tier_letter(), s.tier_css_class()),
                    None => (None, '—', "tier-none"),
                };
                CutCandidate {
                    name,
                    cost,
                    copies,
                    wr,
                    tier_letter,
                    tier_css,
                }
            })
            .collect();

        // Sort weakest Deck WR first (unknown stats pushed to bottom)
        rows.sort_by(|a, b| match (a.wr, b.wr) {
            (Some(wa), Some(wb)) => wa.total_cmp(&wb),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => a.name.cmp(&b.name),
        });

        while let Some(child) = self.cut_list.first_child() {
            self.cut_list.remove(&child);
        }

        // Show top `to_cut + 3` weakest cards (up to 9 rows); mark the weakest `to_cut`
        // copies with a clear red indented left dent + CUT badge.
        let show_limit = (to_cut + 3).clamp(5, 9);
        let mut remaining_cuts = to_cut;
        for item in rows.into_iter().take(show_limit) {
            let is_cut = remaining_cuts > 0 && item.wr.is_some();
            if is_cut {
                remaining_cuts = remaining_cuts.saturating_sub(item.copies);
            }

            let row = GtkBox::new(Orientation::Horizontal, 6);
            row.add_css_class("ar-cut-row");
            if is_cut {
                row.add_css_class("is-cut");
            }

            let mana = Label::new(Some(&item.cost.to_string()));
            mana.add_css_class("ar-cut-mana");

            let label_text = if item.copies > 1 {
                format!("{} ×{}", item.name, item.copies)
            } else {
                item.name
            };
            let name_lbl = Label::new(Some(&label_text));
            name_lbl.add_css_class("ar-cut-name");
            name_lbl.set_hexpand(true);
            name_lbl.set_xalign(0.0);
            name_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            name_lbl.set_max_width_chars(20);

            let tier = Label::new(Some(&item.tier_letter.to_string()));
            tier.add_css_class("ar-tier-badge");
            tier.add_css_class(item.tier_css);

            let wr_txt = item
                .wr
                .map(|w| format!("{w:.1}%"))
                .unwrap_or_else(|| "—".to_string());
            let wr_lbl = Label::new(Some(&wr_txt));
            wr_lbl.add_css_class("ar-cut-wr");

            row.append(&mana);
            row.append(&name_lbl);
            row.append(&tier);
            row.append(&wr_lbl);

            if is_cut {
                let tag = Label::new(Some(tr("CUT")));
                tag.add_css_class("ar-cut-tag");
                row.append(&tag);
            }
            self.cut_list.append(&row);
        }

        // Float directly to the left of Hearthstone's right-side Arena deck tray
        game_anchor::place(
            &self.cut_win,
            geom,
            GameAnchor::TopRight {
                right: 500.0,
                y: 165.0,
            },
        );
        game_anchor::refit(&self.cut_win);
    }

    fn apply_css(win: &Window) {
        let provider = CssProvider::new();
        provider.load_from_string(ARENA_PICKER_CSS);
        gtk4::style_context_add_provider_for_display(
            &WidgetExt::display(win),
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn populate_synergy_popup(container: &GtkBox, links: &[SynergyLink]) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
    let hdr = Label::new(Some(tr("DECK SYNERGY")));
    hdr.add_css_class("ar-syn-hdr");
    hdr.set_xalign(0.0);
    container.append(&hdr);

    for link in links {
        let row = GtkBox::new(Orientation::Horizontal, 8);
        row.add_css_class("ar-syn-row");

        let sign = Label::new(Some(if link.is_negative() { "−" } else { "+" }));
        sign.add_css_class(if link.is_negative() {
            "ar-syn-sign-neg"
        } else {
            "ar-syn-sign-pos"
        });

        let name = Label::new(Some(&link.card_name));
        name.add_css_class("ar-syn-name");
        name.set_hexpand(true);
        name.set_xalign(0.0);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        name.set_max_width_chars(20);

        let tag = Label::new(Some(tr(link.reason)));
        tag.add_css_class(if link.is_negative() {
            "ar-syn-tag-neg"
        } else {
            "ar-syn-tag-pos"
        });

        row.append(&sign);
        row.append(&name);
        row.append(&tag);
        container.append(&row);
    }
}

fn draft_offer_key(snap: &ArenaDraftSnapshot) -> String {
    let ids: Vec<&str> = snap.options.iter().map(|o| o.card_id.as_str()).collect();
    format!(
        "{:?}:{}:{}:{}:{}:{}",
        snap.step,
        snap.underground,
        snap.pick_number,
        snap.redrafting,
        snap.drafted_deck.len(),
        ids.join(",")
    )
}

fn pretty_class_name(slug: &str) -> String {
    match slug {
        "deathknight" => "Death Knight",
        "demonhunter" => "Demon Hunter",
        "druid" => "Druid",
        "hunter" => "Hunter",
        "mage" => "Mage",
        "paladin" => "Paladin",
        "priest" => "Priest",
        "rogue" => "Rogue",
        "shaman" => "Shaman",
        "warlock" => "Warlock",
        "warrior" => "Warrior",
        other => other,
    }
    .to_string()
}

const ARENA_PICKER_CSS: &str = r#"
    .ar-overlay-window {
        background-color: transparent;
    }
    .ar-bar {
        background-color: rgba(24, 20, 15, 0.94);
        border: 1px solid rgba(148, 122, 82, 0.56);
        border-radius: 8px;
        padding: 4px 10px;
    }
    .ar-title {
        color: #e5bc5b;
        font-size: 9.5pt;
        font-weight: 700;
    }
    .ar-mode-pill {
        background-color: rgba(154, 114, 44, 0.34);
        color: #f8de96;
        border: 1px solid rgba(229, 188, 91, 0.55);
        border-radius: 5px;
        padding: 1px 6px;
        font-size: 8pt;
        font-weight: 700;
    }
    .ar-close-btn {
        background-color: rgba(45, 37, 29, 0.92);
        color: #cfc3af;
        border: 1px solid rgba(148, 122, 82, 0.44);
        border-radius: 5px;
        padding: 1px 6px;
        font-size: 8.5pt;
        font-weight: 700;
    }
    .ar-close-btn:hover {
        background-color: rgba(130, 56, 48, 0.65);
        color: #fff2ef;
        border-color: rgba(224, 122, 112, 0.72);
    }
    .ar-slot-card {
        background-color: rgba(24, 20, 15, 0.95);
        border: 1px solid rgba(148, 122, 82, 0.56);
        border-radius: 9px;
        padding: 6px 10px;
        min-width: 184px;
    }
    .ar-slot-card.best-choice {
        border: 1.5px solid #e5bc5b;
        background-color: rgba(34, 28, 19, 0.97);
    }
    .ar-card-name {
        color: #f2eadc;
        font-size: 9pt;
        font-weight: 700;
    }
    .ar-chip {
        background-color: rgba(94, 146, 190, 0.28);
        color: #b4dcff;
        border: 1px solid rgba(130, 186, 232, 0.55);
        border-radius: 5px;
        padding: 0 5px;
        font-size: 7.8pt;
        font-weight: 700;
    }
    .ar-tier-badge {
        border-radius: 5px;
        padding: 1px 7px;
        font-size: 9.5pt;
        font-weight: 800;
        min-width: 16px;
    }
    .ar-tier-badge.tier-s {
        background-color: rgba(229, 188, 91, 0.22);
        color: #f8de96;
        border: 1px solid #e5bc5b;
    }
    .ar-tier-badge.tier-a {
        background-color: rgba(123, 196, 127, 0.20);
        color: #9ee4a2;
        border: 1px solid rgba(123, 196, 127, 0.72);
    }
    .ar-tier-badge.tier-b {
        background-color: rgba(114, 168, 214, 0.20);
        color: #a8d8ff;
        border: 1px solid rgba(114, 168, 214, 0.68);
    }
    .ar-tier-badge.tier-c {
        background-color: rgba(186, 144, 96, 0.20);
        color: #e4c196;
        border: 1px solid rgba(186, 144, 96, 0.60);
    }
    .ar-tier-badge.tier-d {
        background-color: rgba(196, 108, 98, 0.20);
        color: #f0a49b;
        border: 1px solid rgba(196, 108, 98, 0.62);
    }
    .ar-tier-badge.tier-none {
        background-color: rgba(60, 52, 42, 0.65);
        color: #a69882;
        border: 1px solid rgba(148, 122, 82, 0.35);
    }
    .ar-wr {
        color: #f2eadc;
        font-size: 10.5pt;
        font-weight: 800;
        font-family: monospace;
    }
    .ar-delta {
        font-size: 8.2pt;
        font-weight: 700;
        font-family: monospace;
        padding: 1px 4px;
        border-radius: 4px;
    }
    .ar-delta.syn-pos {
        color: #8ee094;
        background-color: rgba(74, 124, 77, 0.26);
    }
    .ar-delta.syn-neg {
        color: #f29d94;
        background-color: rgba(164, 62, 54, 0.32);
    }
    .ar-best-badge {
        background-color: #e5bc5b;
        color: #1c1610;
        border-radius: 5px;
        padding: 1px 6px;
        font-size: 7.8pt;
        font-weight: 800;
    }
    .ar-detail {
        color: #b7aa94;
        font-size: 8.2pt;
    }
    .ar-syn-popup {
        background-color: rgba(20, 16, 12, 0.97);
        border: 1px solid rgba(196, 158, 92, 0.62);
        border-radius: 9px;
        padding: 7px 10px;
        min-width: 210px;
    }
    .ar-syn-hdr {
        color: #d6b262;
        font-size: 7.6pt;
        font-weight: 800;
        letter-spacing: 0.6px;
        margin-bottom: 2px;
    }
    .ar-syn-row {
        padding: 1px 0;
    }
    .ar-syn-sign-pos {
        color: #7bc47f;
        font-size: 9.5pt;
        font-weight: 800;
        min-width: 11px;
    }
    .ar-syn-sign-neg {
        color: #e88479;
        font-size: 9.5pt;
        font-weight: 800;
        min-width: 11px;
    }
    .ar-syn-name {
        color: #f2eadc;
        font-size: 8.6pt;
        font-weight: 600;
    }
    .ar-syn-tag-pos {
        color: #9ed9a2;
        font-size: 7.8pt;
        font-weight: 700;
    }
    .ar-syn-tag-neg {
        color: #f29d94;
        font-size: 7.8pt;
        font-weight: 700;
    }
    .ar-cut-panel {
        background-color: rgba(24, 20, 15, 0.96);
        border: 1px solid rgba(196, 158, 92, 0.60);
        border-radius: 10px;
        padding: 9px 11px;
        min-width: 268px;
    }
    .ar-cut-title {
        color: #f29d94;
        font-size: 10pt;
        font-weight: 800;
        letter-spacing: 0.4px;
    }
    .ar-cut-sub {
        color: #b7aa94;
        font-size: 8.2pt;
        margin-bottom: 2px;
    }
    .ar-cut-row {
        background-color: rgba(38, 32, 24, 0.78);
        border: 1px solid rgba(148, 122, 82, 0.30);
        border-radius: 6px;
        padding: 4px 7px;
    }
    .ar-cut-row.is-cut {
        margin-left: 8px;
        background-color: rgba(116, 44, 38, 0.34);
        border-color: rgba(224, 122, 112, 0.56);
        border-left: 3px solid #e07a70;
    }
    .ar-cut-mana {
        background-color: #2f5b8f;
        color: #f6f2ea;
        border: 1px solid rgba(140, 190, 245, 0.55);
        border-radius: 99px;
        padding: 0 6px;
        font-size: 8.4pt;
        font-weight: 800;
        min-width: 14px;
    }
    .ar-cut-name {
        color: #f2eadc;
        font-size: 8.8pt;
        font-weight: 600;
    }
    .ar-cut-wr {
        color: #e6dac4;
        font-size: 8.8pt;
        font-weight: 700;
        font-family: monospace;
    }
    .ar-cut-tag {
        background-color: rgba(212, 88, 78, 0.85);
        color: #fff6f4;
        border-radius: 4px;
        padding: 1px 5px;
        font-size: 7.4pt;
        font-weight: 800;
    }
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::hs_memory::ArenaDraftOption;

    #[test]
    fn offer_key_changes_when_options_or_pick_change() {
        let a = ArenaDraftSnapshot {
            underground: false,
            step: ArenaDraftStep::Card,
            pick_number: 1,
            redrafting: false,
            hero_card_id: Some("HERO_08".into()),
            drafted_deck: Vec::new(),
            options: vec![ArenaDraftOption {
                card_id: "CS2_029".into(),
                package_card_ids: vec![],
            }],
        };
        let mut b = a.clone();
        b.pick_number = 2;
        assert_ne!(draft_offer_key(&a), draft_offer_key(&b));
    }
}
