//! Arena Draft Card & Hero Picker overlay — floats live tier & winrate stats
//! directly above each of the 3 offered Heroes, Legendary Buckets, or Cards on
//! Hearthstone's Arena Draft screen (both Classic Arena and Underground Arena).
//!
//! Driven by live Mono memory (`DraftDisplay.s_instance` + `DraftManager` via
//! [`crate::services::hs_memory::arena_draft_view`]) and current-patch Firestone
//! Arena stats ([`crate::services::arena_stats::ArenaStatsService`]).

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, CssProvider, GestureClick, Label, Orientation, Window};

use crate::data::cards::card_name_for_id;
use crate::i18n::{tr, trf};
use crate::services::arena_stats::{
    ARENA_STATS_REV, ArenaMode, ArenaStatsService, class_slug_from_hero_id,
};
use crate::services::hs_memory::{
    self, ArenaDraftSnapshot, ArenaDraftStep, VIEW_REV,
};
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
    name_lbl: Label,
    chip_lbl: Label,
    tier_lbl: Label,
    wr_lbl: Label,
    best_lbl: Label,
    detail_lbl: Label,
}

/// Self-contained Arena Draft floating overlay manager.
pub struct ArenaPickerPanel {
    header_win: Window,
    title_lbl: Label,
    mode_lbl: Label,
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

            let row1 = GtkBox::new(Orientation::Horizontal, 6);
            let tier_lbl = Label::new(Some("—"));
            tier_lbl.add_css_class("ar-tier-badge");
            let wr_lbl = Label::new(Some(tr("Loading…")));
            wr_lbl.add_css_class("ar-wr");
            wr_lbl.set_hexpand(true);
            wr_lbl.set_xalign(0.0);
            let best_lbl = Label::new(Some(tr("★ BEST")));
            best_lbl.add_css_class("ar-best-badge");
            best_lbl.set_visible(false);
            row1.append(&tier_lbl);
            row1.append(&wr_lbl);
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

            slots.push(ArenaSlotWidgets {
                win,
                card_box,
                name_lbl,
                chip_lbl,
                tier_lbl,
                wr_lbl,
                best_lbl,
                detail_lbl,
            });
        }

        let dismissed_key: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

        let panel = Rc::new(Self {
            header_win,
            title_lbl,
            mode_lbl,
            slots,
            last_sig: Cell::new(0),
            dismissed_key: Rc::clone(&dismissed_key),
            placed_geom: Cell::new(None),
        });

        // Wire close button (hides only for the current draft offer until cards change)
        {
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
        for s in &self.slots {
            if s.win.is_visible() {
                s.win.set_visible(false);
            }
        }
    }

    fn tick(&self) {
        let opacity = user_layout::overlay_opacity();
        self.header_win.set_opacity(opacity);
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

        self.render_and_place(&snap, &geom);
    }

    fn render_and_place(&self, snap: &ArenaDraftSnapshot, geom: &WindowGeometry) {
        let stats_svc = ArenaStatsService::global();
        let mode = ArenaMode::from_underground(snap.underground);
        let count = snap.options.len().min(MAX_SLOTS);

        // Header bar text
        let header_title = match snap.step {
            ArenaDraftStep::Hero => tr("Arena Hero Pick").to_string(),
            ArenaDraftStep::HeroPower => tr("Arena Hero Power").to_string(),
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

        // Resolve stats & best index across the 3 slots
        let class_slug = snap
            .hero_card_id
            .as_deref()
            .and_then(class_slug_from_hero_id);

        let mut best_idx: Option<usize> = None;
        let mut best_score = f64::NEG_INFINITY;

        enum Resolved {
            Hero(Option<crate::services::arena_stats::ArenaClassStat>),
            Card(Option<crate::services::arena_stats::ArenaCardStat>),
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
                ArenaDraftStep::Card | ArenaDraftStep::HeroPower => {
                    let st = stats_svc.lookup_card(
                        mode,
                        class_slug,
                        &opt.card_id,
                        &opt.package_card_ids,
                    );
                    if let Some(ref s) = st {
                        let sc = s.primary_score();
                        if sc > best_score {
                            best_score = sc;
                            best_idx = Some(i);
                        }
                    }
                    resolved.push(Resolved::Card(st));
                }
            }
        }

        // Populate each visible slot widget
        for (i, slot) in self.slots.iter().enumerate() {
            if i >= count {
                slot.win.set_visible(false);
                continue;
            }
            let opt = &snap.options[i];
            let is_best = best_idx == Some(i) && count > 1;
            let display_name = card_name_for_id(&opt.card_id).unwrap_or_else(|| {
                class_slug_from_hero_id(&opt.card_id)
                    .map(pretty_class_name)
                    .unwrap_or_else(|| opt.card_id.clone())
            });
            slot.name_lbl.set_text(&display_name);

            for cls in ["tier-s", "tier-a", "tier-b", "tier-c", "tier-d", "tier-none"] {
                slot.tier_lbl.remove_css_class(cls);
            }
            if is_best {
                slot.card_box.add_css_class("best-choice");
            } else {
                slot.card_box.remove_css_class("best-choice");
            }
            slot.best_lbl.set_visible(is_best);

            match &resolved[i] {
                Resolved::Hero(Some(st)) => {
                    slot.chip_lbl.set_visible(false);
                    slot.tier_lbl.set_text(&st.tier_letter().to_string());
                    slot.tier_lbl.add_css_class(st.tier_css_class());
                    slot.wr_lbl.set_text(&format!("{:.1}% WR", st.winrate_pct));
                    slot.detail_lbl.set_text(&trf(
                        "Avg {} wins · {}",
                        &[&format!("{:.2}", st.avg_wins), &fmt_games(st.total_games)],
                    ));
                }
                Resolved::Hero(None) => {
                    slot.chip_lbl.set_visible(false);
                    slot.tier_lbl.set_text("—");
                    slot.tier_lbl.add_css_class("tier-none");
                    slot.wr_lbl.set_text(tr("Loading…"));
                    slot.detail_lbl.set_text(tr("Fetching Arena class stats"));
                }
                Resolved::Card(Some(st)) => {
                    if !opt.package_card_ids.is_empty() {
                        slot.chip_lbl
                            .set_text(&format!("+{}", opt.package_card_ids.len()));
                        slot.chip_lbl.set_visible(true);
                    } else {
                        slot.chip_lbl.set_visible(false);
                    }
                    slot.tier_lbl.set_text(&st.tier_letter().to_string());
                    slot.tier_lbl.add_css_class(st.tier_css_class());
                    slot.wr_lbl.set_text(&format!("{:.1}%", st.primary_score()));
                    if st.is_bucket {
                        slot.detail_lbl.set_text(&trf(
                            "Bucket WR · {}",
                            &[&fmt_games(st.deck_games)],
                        ));
                    } else if let Some(drawn) = st.drawn_winrate_pct {
                        slot.detail_lbl.set_text(&trf(
                            "Deck {}% · Drawn {}%",
                            &[
                                &format!("{:.1}", st.deck_winrate_pct),
                                &format!("{:.1}", drawn),
                            ],
                        ));
                    } else {
                        slot.detail_lbl.set_text(&trf(
                            "Deck {}% · {}",
                            &[
                                &format!("{:.1}", st.deck_winrate_pct),
                                &fmt_games(st.deck_games),
                            ],
                        ));
                    }
                }
                Resolved::Card(None) => {
                    slot.chip_lbl.set_visible(false);
                    slot.tier_lbl.set_text("—");
                    slot.tier_lbl.add_css_class("tier-none");
                    slot.wr_lbl.set_text(tr("No data"));
                    slot.detail_lbl.set_text(tr("Not enough games this patch"));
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
                // 3 Hero portraits centered across the Arena screen
                [0.295, 0.500, 0.705],
                220.0,
                0.500,
                156.0,
            ),
            ArenaDraftStep::Card | ArenaDraftStep::HeroPower => (
                // 3 Cards sit in the left ~74% playfield (right ~26% is the Arena deck tray)
                [0.205, 0.395, 0.585],
                195.0,
                0.395,
                132.0,
            ),
        };

        let header_w_est = 250.0;
        let hx = (playfield_left + playfield_w * header_cx - header_w_est * 0.5).max(16.0);
        game_anchor::place(&self.header_win, geom, GameAnchor::TopLeft { x: hx, y: header_y });
        if !self.header_win.is_visible() {
            game_anchor::refit(&self.header_win);
        }

        let card_w_est = 216.0;
        for (i, slot) in self.slots.iter().enumerate().take(count) {
            let cx = playfield_left + playfield_w * centers[i];
            let sx = (cx - card_w_est * 0.5).max(12.0);
            game_anchor::place(&slot.win, geom, GameAnchor::TopLeft { x: sx, y: card_y });
            if !slot.win.is_visible() {
                game_anchor::refit(&slot.win);
            }
        }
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

fn draft_offer_key(snap: &ArenaDraftSnapshot) -> String {
    let ids: Vec<&str> = snap.options.iter().map(|o| o.card_id.as_str()).collect();
    format!(
        "{:?}:{}:{}:{}:{}",
        snap.step,
        snap.underground,
        snap.pick_number,
        snap.redrafting,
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

fn fmt_games(n: u32) -> String {
    if n >= 1000 {
        format!("{:.1}k", f64::from(n) / 1000.0)
    } else {
        format!("{n}")
    }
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
        padding: 7px 10px;
        min-width: 196px;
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
            options: vec![ArenaDraftOption {
                card_id: "CS2_029".into(),
                package_card_ids: vec![],
            }],
        };
        let mut b = a.clone();
        b.pick_number = 2;
        assert_ne!(draft_offer_key(&a), draft_offer_key(&b));
    }

    #[test]
    fn formats_game_counts_compactly() {
        assert_eq!(fmt_games(420), "420");
        assert_eq!(fmt_games(12500), "12.5k");
    }
}
