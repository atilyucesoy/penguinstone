//! Minion list, the way HDT and Firestone do it: a bar of buttons for
//! tavern tiers, the lobby's tribes, keywords, tavern spells and comp
//! guides. Clicking one opens the matching list under the bar:
//!
//! * a tier: that tier's minions grouped by tribe, spells at the bottom;
//! * a tribe or keyword: those minions grouped by tier;
//! * spells: tavern spells by tier;
//! * comps: HSReplay's comp guides; clicking a comp lists its core and
//!   add-on minions.
//!
//! Only the lobby's tribes are listed once all five are known. Minions
//! Bob is offering right now are highlighted. Hovering a row shows the
//! card text at the bottom.

use crate::i18n::{tr, tr_shared, trf};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use gdk4::gdk_pixbuf;
use gdk4::prelude::GdkCairoContextExt;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, CssProvider, DrawingArea, EventControllerMotion, GestureClick, Label, Orientation,
    Picture, PolicyType, ScrolledWindow, Window,
};

use crate::services::card_art::CardArtService;
use crate::services::minion_pool::{self, Keyword, Live, PoolCard, Tribe, LIVE_REV};
use crate::services::mmr::GAME_GEOMETRY;
use crate::ui::composition_viewmodel::CompositionGuidesViewModel;
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use crate::ui::panels::game_anchor::{self, GameAnchor};

/// Flush right of the board, under the top bar (1080p units).
const ANCHOR: GameAnchor = GameAnchor::TopRight { right: 2.0, y: 48.0 };
/// Panel width in 1080p-ish logical pixels.
const WIDTH: i32 = 272;
/// Art strip on each row.
const ART_W: i32 = 110;
const ROW_H: i32 = 26;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Tier(i32),
    Tribe(Tribe),
    Keyword(Keyword),
    Spells,
    Comps,
    Comp(i32),
}

pub struct MinionTiersPanel {
    window: Window,
    header: GtkBox,
    scroller: ScrolledWindow,
    list: GtkBox,
    info: Label,
    view: Cell<Option<View>>,
    max_h: Cell<i32>,
    rev: Cell<u64>,
    comps_loaded: Cell<bool>,
    placed_for: Cell<Option<(i32, i32, u32, u32)>>,
    card_art: Arc<CardArtService>,
    comps: Arc<RwLock<CompositionGuidesViewModel>>,
    /// Header key last built, to skip rebuilding the bar.
    header_key: RefCell<String>,
    popup: CardPopup,
    last_why: RefCell<String>,
}

/// Full card (normal and golden) next to the panel while a row is hovered.
struct CardPopup {
    window: Window,
    normal: Picture,
    golden: Picture,
    renders: Arc<CardArtService>,
    /// Card shown (or being loaded); stale loads are dropped.
    current: Rc<RefCell<String>>,
    /// Bumped on every enter/leave, so a delayed hide can tell it's stale.
    generation: Rc<Cell<u64>>,
}

const CARD_W: i32 = 200;
const CARD_H: i32 = 262;

impl CardPopup {
    fn new() -> Self {
        let window = Window::builder()
            .title("Battlegrounds Card")
            .decorated(false)
            .resizable(false)
            .build();
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("battlegrounds-tracker-minion-card");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Right, true);
        window.set_anchor(Edge::Left, false);
        window.set_anchor(Edge::Bottom, false);
        window.add_css_class("bgt-mt-card-window");
        let row = GtkBox::new(Orientation::Horizontal, 4);
        row.add_css_class("bgt-mt-card");
        let pic = || {
            let p = Picture::new();
            p.set_size_request(CARD_W, CARD_H);
            p.set_can_shrink(true);
            p.set_content_fit(gtk4::ContentFit::Contain);
            p
        };
        let normal = pic();
        let golden = pic();
        row.append(&normal);
        row.append(&golden);
        window.set_child(Some(&row));
        crate::ui::layer::set_click_through(&window, true);
        Self {
            window,
            normal,
            golden,
            renders: Arc::new(CardArtService::card_renders()),
            current: Rc::new(RefCell::new(String::new())),
            generation: Rc::new(Cell::new(0)),
        }
    }

    fn load(&self, pic: &Picture, id: String) {
        pic.set_paintable(None::<&gdk4::Paintable>);
        let renders = Arc::clone(&self.renders);
        let current = Rc::clone(&self.current);
        let key = current.borrow().clone();
        let pic = pic.clone();
        glib::spawn_future_local(async move {
            if let Ok(path) = renders.get(&id).await {
                if *current.borrow() == key {
                    pic.set_filename(Some(&path));
                }
            }
        });
    }

    fn hide_soon(&self) {
        let g = self.generation.get() + 1;
        self.generation.set(g);
        let generation = Rc::clone(&self.generation);
        let w = self.window.clone();
        let current = Rc::clone(&self.current);
        glib::timeout_add_local_once(Duration::from_millis(120), move || {
            if generation.get() == g {
                w.set_visible(false);
                current.borrow_mut().clear();
            }
        });
    }

    fn hide(&self) {
        self.generation.set(self.generation.get() + 1);
        self.window.set_visible(false);
        self.current.borrow_mut().clear();
    }
}

impl MinionTiersPanel {
    pub fn new(comps: Arc<RwLock<CompositionGuidesViewModel>>) -> Rc<Self> {
        let card_art = Arc::new(CardArtService::tiles());
        let window = Window::builder()
            .title("Battlegrounds Minions")
            .decorated(false)
            .resizable(false)
            .build();
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("battlegrounds-tracker-minions");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Right, true);
        window.set_anchor(Edge::Left, false);
        window.set_anchor(Edge::Bottom, false);
        window.add_css_class("bgt-mt-window");

        let outer = GtkBox::new(Orientation::Vertical, 0);
        outer.add_css_class("bgt-mt");
        outer.set_size_request(WIDTH, -1);

        let header = GtkBox::new(Orientation::Vertical, 4);
        header.add_css_class("bgt-mt-header");
        header.set_hexpand(true);
        outer.append(&header);

        let list = GtkBox::new(Orientation::Vertical, 0);
        let scroller = ScrolledWindow::new();
        scroller.set_policy(PolicyType::Never, PolicyType::Automatic);
        scroller.set_propagate_natural_height(true);
        scroller.set_overlay_scrolling(false);
        scroller.set_child(Some(&list));
        scroller.set_visible(false);
        scroller.add_css_class("bgt-mt-scroll");
        outer.append(&scroller);

        let info = Label::new(None);
        info.add_css_class("bgt-mt-info");
        info.set_wrap(true);
        info.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        info.set_lines(4);
        info.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        info.set_xalign(0.0);
        info.set_yalign(0.0);
        info.set_max_width_chars(1);
        info.set_hexpand(true);
        info.set_visible(false);
        outer.append(&info);
        window.set_child(Some(&outer));

        let css = CssProvider::new();
        css.load_from_string(CSS);
        gtk4::style_context_add_provider_for_display(
            &WidgetExt::display(&window),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        let panel = Rc::new(Self {
            window,
            header,
            scroller,
            list,
            info,
            view: Cell::new(None),
            max_h: Cell::new(500),
            rev: Cell::new(0),
            comps_loaded: Cell::new(false),
            placed_for: Cell::new(None),
            card_art,
            comps,
            header_key: RefCell::new(String::new()),
            popup: CardPopup::new(),
            last_why: RefCell::new(String::new()),
        });
        let weak = Rc::downgrade(&panel);
        glib::timeout_add_local(Duration::from_millis(300), move || match weak.upgrade() {
            Some(p) => {
                p.tick();
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });
        panel
    }

    fn tick(self: &Rc<Self>) {
        if let Some(spec) = REQUEST.lock().ok().and_then(|mut r| r.take()) {
            let already = spec == "comps" && matches!(self.view.get(), Some(View::Comps | View::Comp(_)));
            if already {
                self.open(None);
            } else {
                self.demo_open(&spec);
            }
        }
        let game = GAME_GEOMETRY.lock().ok().and_then(|g| *g);
        let in_menu = crate::services::mmr::MENU_VISIBLE.load(Ordering::Relaxed);
        let in_constructed = crate::ui::constructed_overlay::is_constructed_active();
        let preview_bg =
            crate::ui::preview::active_mode() == crate::ui::preview::PreviewMode::Battlegrounds;
        let mem = crate::services::hs_memory::view();
        let mem_blocks_bg = !preview_bg
            && mem.ok
            && mem
                .scene
                .is_some_and(|s| s != crate::services::hs_memory::SCENE_GAMEPLAY);
        let live = minion_pool::live();
        let show = live.in_game
            && !in_menu
            && !in_constructed
            && !mem_blocks_bg
            && minion_pool::pool().is_some()
            && !forced_off();
        let why = format!(
            "in game {}, menu {}, card pool {}, switched off {}, game window {}",
            live.in_game,
            in_menu,
            minion_pool::pool().is_some(),
            forced_off(),
            game.is_some()
        );
        if *self.last_why.borrow() != why {
            tracing::info!("Minion list: {why}");
            *self.last_why.borrow_mut() = why;
        }
        let Some(game) = game.filter(|_| show) else {
            if self.window.is_visible() {
                self.window.set_visible(false);
                self.popup.hide();
            }
            self.placed_for.set(None);
            return;
        };
        let comps_loaded = self.comps.read().map(|c| c.is_loaded()).unwrap_or(false);
        let rev = LIVE_REV
            .load(Ordering::Relaxed)
            .wrapping_add(crate::ui::user_layout::rev().wrapping_mul(10_007));
        let key = Some((game.x, game.y, game.width, game.height));
        if rev == self.rev.get() && key == self.placed_for.get() && comps_loaded == self.comps_loaded.get() {
            return;
        }
        let moved = key != self.placed_for.get();
        self.rev.set(rev);
        self.comps_loaded.set(comps_loaded);
        self.placed_for.set(key);

        let scale = crate::ui::layer::ui_scale().max(1) as f64;
        let max_h = (game.height as f64 / scale * 0.55) as i32;
        self.max_h.set(max_h.max(200));

        let header_changed = self.build_header(&live);
        let scroll = self.scroller.vadjustment().value();
        self.build_list(&live);
        if scroll > 0.0 {
            let adj = self.scroller.vadjustment();
            glib::idle_add_local_once(move || adj.set_value(scroll));
        }
        game_anchor::place(&self.window, &game, ANCHOR);
        if header_changed || moved || !self.window.is_visible() {
            game_anchor::refit(&self.window);
        }
    }

    /// Opens a view by name ("tier3", "tribe:Beast", "kw:D", "spells",
    /// "comps", "comp:110"); for demos.
    #[doc(hidden)]
    pub fn demo_open(self: &Rc<Self>, spec: &str) {
        let v = if let Some(t) = spec.strip_prefix("tier") {
            t.parse().ok().map(View::Tier)
        } else if let Some(t) = spec.strip_prefix("tribe:") {
            Tribe::REAL.iter().find(|x| x.css().eq_ignore_ascii_case(t)).map(|x| View::Tribe(*x))
        } else if let Some(k) = spec.strip_prefix("kw:") {
            Keyword::ALL.iter().find(|x| x.short() == k).map(|x| View::Keyword(*x))
        } else if let Some(id) = spec.strip_prefix("comp:") {
            id.parse().ok().map(View::Comp)
        } else if spec == "comps" {
            Some(View::Comps)
        } else if spec == "spells" {
            Some(View::Spells)
        } else {
            None
        };
        self.open(v);
    }

    /// Opens `v`, or closes it when it's already open.
    fn toggle(self: &Rc<Self>, v: View) {
        tracing::debug!("BG minion tiers button clicked: {:?}", v);
        let next = if self.view.get() == Some(v) { None } else { Some(v) };
        self.open(next);
    }

    fn open(self: &Rc<Self>, v: Option<View>) {
        self.view.set(v);
        self.header_key.borrow_mut().clear();
        let live = minion_pool::live();
        self.build_header(&live);
        self.build_list(&live);
        self.scroller.vadjustment().set_value(0.0);
        game_anchor::refit(&self.window);
    }

    /// Rebuilds the button bar if something on it changed.
    fn build_header(self: &Rc<Self>, live: &Live) -> bool {
        let max_tier = live.max_tier.max(6);
        let use_text = crate::ui::user_layout::tribe_text_labels();
        let enabled_kws: Vec<Keyword> = Keyword::ALL
            .into_iter()
            .filter(|k| crate::ui::user_layout::bg_keyword_enabled(k.short(), !k.is_extra()))
            .collect();
        let kw_sig: String = enabled_kws.iter().map(|k| k.short()).collect::<Vec<_>>().join(",");
        let key = format!(
            "{:?}|{:?}|{}|{}|{}|{}",
            self.view.get(),
            live.tribes,
            live.tier,
            max_tier,
            use_text,
            kw_sig
        );
        if *self.header_key.borrow() == key {
            return false;
        }
        *self.header_key.borrow_mut() = key;
        clear(&self.header);
        let current = self.view.get();

        // Row 1: Clean, compact flat Tavern Tier numerals (1..6 or 7)
        let tier_row = GtkBox::new(Orientation::Horizontal, 3);
        tier_row.add_css_class("bgt-mt-tier-row");
        tier_row.set_homogeneous(true);
        for t in 1..=max_tier {
            let b = self.button(
                &t.to_string(),
                &trf("Tavern tier {} minions", &[&t]),
                View::Tier(t),
                current,
            );
            b.add_css_class("bgt-mt-tier");
            b.set_xalign(0.5);
            if t == live.tier {
                b.add_css_class("current");
            }
            tier_row.append(&b);
        }
        self.header.append(&tier_row);

        // Row 2: Centered/balanced official Battlegrounds tribe coins + Spells & Comps flush right
        let sub_row = GtkBox::new(Orientation::Horizontal, 4);
        sub_row.add_css_class("bgt-mt-sub-row");

        let tribes_box = GtkBox::new(Orientation::Horizontal, 4);
        tribes_box.set_hexpand(true);
        tribes_box.set_halign(gtk4::Align::Center);
        tribes_box.set_valign(gtk4::Align::Center);
        let shown: Vec<Tribe> = if live.tribes.is_empty() {
            Vec::new()
        } else {
            live.tribes.clone()
        };
        for t in &shown {
            if use_text {
                let b = self.button(t.short(), t.name(), View::Tribe(*t), current);
                b.add_css_class("bgt-mt-tribe");
                b.add_css_class(t.css());
                b.set_xalign(0.5);
                tribes_box.append(&b);
            } else {
                let b = self.tribe_icon_button(*t, current);
                tribes_box.append(&b);
            }
        }
        let missing = minion_pool::LOBBY_TRIBES.saturating_sub(shown.len());
        if missing > 0 && shown.is_empty() {
            let q = Label::new(Some(tr("Tribes…")));
            q.add_css_class("bgt-mt-unknown");
            tribes_box.append(&q);
        }
        sub_row.append(&tribes_box);

        let vdiv = GtkBox::new(Orientation::Vertical, 0);
        vdiv.add_css_class("bgt-mt-vdiv");
        vdiv.set_valign(gtk4::Align::Center);
        sub_row.append(&vdiv);

        let modes_box = GtkBox::new(Orientation::Horizontal, 3);
        modes_box.set_valign(gtk4::Align::Center);
        let spells_btn = self.button(tr("Spells"), tr("Tavern spells"), View::Spells, current);
        spells_btn.add_css_class("bgt-mt-mode");
        let comps_btn = self.button(tr("Comps"), tr("Comp guides with their minions"), View::Comps, current);
        comps_btn.add_css_class("bgt-mt-mode");
        modes_box.append(&spells_btn);
        modes_box.append(&comps_btn);
        sub_row.append(&modes_box);
        self.header.append(&sub_row);

        // Row 3 (optional): Intact, quiet compact ability pills (single row up to 7, else 2 balanced rows)
        if !enabled_kws.is_empty() {
            let per_row = if enabled_kws.len() <= 7 {
                enabled_kws.len()
            } else {
                enabled_kws.len().div_ceil(2)
            };
            for chunk in enabled_kws.chunks(per_row) {
                let kw_row = GtkBox::new(Orientation::Horizontal, 3);
                kw_row.set_homogeneous(true);
                for &k in chunk {
                    let b = self.button(kw_pill_label(k), k.name(), View::Keyword(k), current);
                    b.add_css_class("bgt-mt-kw");
                    b.set_xalign(0.5);
                    kw_row.append(&b);
                }
                self.header.append(&kw_row);
            }
        }
        true
    }

    fn attach_tip_and_click(self: &Rc<Self>, widget: &impl IsA<gtk4::Widget>, tip: &str, v: View) {
        if !crate::ui::layer::using_x11() {
            widget.set_tooltip_text(Some(tip));
        } else {
            let info = self.info.clone();
            let tip_s = tip.to_string();
            let motion = EventControllerMotion::new();
            motion.connect_enter(move |_, _, _| {
                if info.is_visible() {
                    info.set_text(&tip_s);
                }
            });
            widget.add_controller(motion);
        }
        let click = GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_released(move |_, _, _, _| {
            if let Some(p) = weak.upgrade() {
                p.toggle(v);
            }
        });
        widget.add_controller(click);
    }

    fn button(self: &Rc<Self>, text: &str, tip: &str, v: View, current: Option<View>) -> Label {
        let b = Label::new(Some(text));
        b.add_css_class("bgt-mt-btn");
        if current == Some(v) || matches!((current, v), (Some(View::Comp(_)), View::Comps)) {
            b.add_css_class("active");
        }
        self.attach_tip_and_click(&b, tip, v);
        b
    }

    fn tribe_icon_button(self: &Rc<Self>, tribe: Tribe, current: Option<View>) -> GtkBox {
        let v = View::Tribe(tribe);
        let active = current == Some(v);
        let btn = GtkBox::new(Orientation::Horizontal, 0);
        btn.add_css_class("bgt-mt-tribe-coin");
        if active {
            btn.add_css_class("active");
        }
        btn.set_halign(gtk4::Align::Center);
        btn.set_valign(gtk4::Align::Center);

        let area = DrawingArea::new();
        area.set_content_width(21);
        area.set_content_height(21);
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_halign(gtk4::Align::Center);
        area.set_valign(gtk4::Align::Center);
        area.set_draw_func(move |_, cr, w, h| {
            crate::ui::panels::tribe_icons::draw_tribe_icon(cr, tribe, active, w as f64, h as f64);
        });
        btn.append(&area);

        self.attach_tip_and_click(&btn, tribe.name(), v);
        btn
    }

    fn build_list(self: &Rc<Self>, live: &Live) {
        self.popup.hide();
        self.fill_list(live);
        // Overlay windows open at their minimum size, so the list's
        // height has to be its minimum too.
        let (_, nat, _, _) = self.list.measure(Orientation::Vertical, WIDTH);
        let h = nat.min(self.max_h.get()).max(1);
        self.scroller.set_min_content_height(-1);
        self.scroller.set_max_content_height(h);
        self.scroller.set_min_content_height(h);
    }

    fn fill_list(self: &Rc<Self>, live: &Live) {
        clear(&self.list);
        let Some(view) = self.view.get() else {
            self.scroller.set_visible(false);
            self.info.set_visible(false);
            return;
        };
        let Some(pool) = minion_pool::pool() else { return };
        self.scroller.set_visible(true);
        self.info.set_visible(true);
        self.info.set_text(tr("Hover a minion to see its text."));
        let lobby = live.known_tribes();
        let max_tier = live.max_tier.max(6);
        let minions = || {
            pool.cards
                .iter()
                .filter(|c| !c.is_spell && c.tier <= max_tier && c.in_lobby(lobby))
        };

        match view {
            View::Tier(t) => {
                if lobby.is_none() {
                    self.note(tr("All tribes are listed until the lobby's five have been seen."));
                }
                let tribes: Vec<Tribe> = match lobby {
                    Some(l) => l.to_vec(),
                    None => Tribe::REAL.to_vec(),
                };
                for tribe in tribes {
                    let cards: Vec<&PoolCard> =
                        minions().filter(|c| c.tier == t && c.tribes.contains(&tribe)).collect();
                    self.group(tribe.name(), Some(tribe), &cards, live);
                }
                let all: Vec<&PoolCard> = minions().filter(|c| c.tier == t && c.tribes.contains(&Tribe::All)).collect();
                self.group(tr("All tribes"), Some(Tribe::All), &all, live);
                let neutral: Vec<&PoolCard> = minions().filter(|c| c.tier == t && c.is_neutral()).collect();
                self.group(tr("Neutral"), None, &neutral, live);
                let spells: Vec<&PoolCard> = pool.cards.iter().filter(|c| c.is_spell && c.tier == t).collect();
                self.group(tr("Tavern spells"), None, &spells, live);
            }
            View::Tribe(tribe) => {
                for t in 1..=max_tier {
                    let cards: Vec<&PoolCard> = minions()
                        .filter(|c| c.tier == t && (c.tribes.contains(&tribe) || c.tribes.contains(&Tribe::All)))
                        .collect();
                    self.group(&trf("Tier {}", &[&t]), None, &cards, live);
                }
            }
            View::Keyword(k) => {
                for t in 1..=max_tier {
                    let cards: Vec<&PoolCard> = minions().filter(|c| c.tier == t && c.keywords.contains(&k)).collect();
                    self.group(&trf("Tier {}", &[&t]), None, &cards, live);
                }
            }
            View::Spells => {
                for t in 1..=max_tier {
                    let cards: Vec<&PoolCard> = pool.cards.iter().filter(|c| c.is_spell && c.tier == t).collect();
                    self.group(&trf("Tier {}", &[&t]), None, &cards, live);
                }
            }
            View::Comps => self.comps_list(live),
            View::Comp(id) => self.comp_detail(id, live),
        }
    }

    fn comps_list(self: &Rc<Self>, live: &Live) {
        let Ok(vm) = self.comps.read() else { return };
        if !vm.is_loaded() {
            self.note(if vm.has_error() { tr("Comp guides couldn't be loaded.") } else { tr("Loading comp guides…") });
            return;
        }
        let lobby = live.known_tribes();
        let fits = |tribe: i32| match (lobby, Tribe::from_race_id(tribe)) {
            (Some(l), Some(t)) => t == Tribe::All || l.contains(&t),
            _ => true,
        };
        let mut guides: Vec<_> = vm.guides().iter().collect();
        guides.sort_by_key(|g| (!fits(g.primary_tribe), g.tier, g.tier_rank));
        let mut other_header = false;
        for g in guides {
            let ok = fits(g.primary_tribe);
            if !ok && !other_header {
                self.section(tr("Tribes not in this lobby"));
                other_header = true;
            }
            let row = GtkBox::new(Orientation::Horizontal, 6);
            row.add_css_class("bgt-mt-comp");
            if !ok {
                row.add_css_class("dim");
            }
            let tier = Label::new(Some(&g.tier_letter.to_string()));
            tier.add_css_class("bgt-mt-comp-tier");
            tier.add_css_class(g.tier_css_class());
            row.append(&tier);
            let text = GtkBox::new(Orientation::Vertical, 0);
            text.set_hexpand(true);
            text.set_valign(gtk4::Align::Center);
            let name = Label::new(Some(&g.name));
            name.set_xalign(0.0);
            name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            name.add_css_class("bgt-mt-name");
            text.append(&name);
            let tribe = Label::new(Some(&format!("{} · {}", tr_shared(&g.tribe), tr_shared(&g.difficulty))));
            tribe.add_css_class("bgt-mt-stats");
            tribe.set_xalign(0.0);
            text.append(&tribe);
            row.append(&text);
            if !g.representative_card.is_empty() {
                row.append(&self.art(&g.representative_card));
            }
            let id = g.id;
            let summary = g.summary.clone();
            self.hover_text(&row, format!("{} — {}", g.name, summary));
            let click = GestureClick::new();
            let weak = Rc::downgrade(self);
            click.connect_released(move |_, _, _, _| {
                if let Some(p) = weak.upgrade() {
                    p.open(Some(View::Comp(id)));
                }
            });
            row.add_controller(click);
            self.list.append(&row);
        }
    }

    fn comp_detail(self: &Rc<Self>, id: i32, live: &Live) {
        let Some(pool) = minion_pool::pool() else { return };
        let Ok(vm) = self.comps.read() else { return };
        let Some(g) = vm.guides().iter().find(|g| g.id == id) else {
            self.note(tr("This comp guide is gone."));
            return;
        };
        let back = Label::new(Some(tr("‹ All comps")));
        back.add_css_class("bgt-mt-back");
        back.set_xalign(0.0);
        let click = GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_released(move |_, _, _, _| {
            if let Some(p) = weak.upgrade() {
                p.open(Some(View::Comps));
            }
        });
        back.add_controller(click);
        self.list.append(&back);
        let head = GtkBox::new(Orientation::Horizontal, 6);
        head.add_css_class("bgt-mt-comp-head");
        let tier = Label::new(Some(&g.tier_letter.to_string()));
        tier.add_css_class("bgt-mt-comp-tier");
        tier.add_css_class(g.tier_css_class());
        head.append(&tier);
        let titles = GtkBox::new(Orientation::Vertical, 0);
        titles.set_hexpand(true);
        let name = Label::new(Some(&g.name));
        name.add_css_class("bgt-mt-comp-title");
        name.set_xalign(0.0);
        name.set_wrap(true);
        name.set_max_width_chars(1);
        name.set_hexpand(true);
        titles.append(&name);
        let sub = Label::new(Some(&format!("{} · {}", tr_shared(&g.tribe), tr_shared(&g.difficulty))));
        sub.add_css_class("bgt-mt-stats");
        sub.set_xalign(0.0);
        titles.append(&sub);
        head.append(&titles);
        if !g.representative_card.is_empty() {
            head.append(&self.art(&g.representative_card));
        }
        self.list.append(&head);
        if !g.summary.is_empty() {
            self.note(&g.summary);
        }
        let cards = |ids: &[i32]| -> Vec<&PoolCard> { ids.iter().filter_map(|d| pool.any_by_dbf(*d)).collect() };
        self.group(tr("Core"), None, &cards(&g.core_cards), live);
        self.group(tr("Add-ons"), None, &cards(&g.addon_cards), live);
        for (title, text) in [
            ("When to commit", &g.when_to_commit),
            ("How to play", &g.how_to_play),
            ("Enablers", &g.common_enablers),
        ] {
            if !text.trim().is_empty() {
                self.section(tr(title));
                self.note(text.trim());
            }
        }
        self.info.set_text(&format!("{}: {}", g.name, tr_shared(&g.difficulty)));
    }

    fn section(&self, title: &str) {
        let h = Label::new(Some(title));
        h.add_css_class("bgt-mt-group");
        h.set_xalign(0.0);
        self.list.append(&h);
    }

    fn note(&self, text: &str) {
        let n = Label::new(Some(text));
        n.add_css_class("bgt-mt-note");
        n.set_wrap(true);
        n.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        n.set_max_width_chars(1);
        n.set_hexpand(true);
        n.set_xalign(0.0);
        self.list.append(&n);
    }

    fn group(self: &Rc<Self>, title: &str, tribe: Option<Tribe>, cards: &[&PoolCard], live: &Live) {
        if cards.is_empty() {
            return;
        }
        if let Some(t) = tribe.filter(|_| !crate::ui::user_layout::tribe_text_labels()) {
            let header = GtkBox::new(Orientation::Horizontal, 5);
            header.add_css_class("bgt-mt-group");
            header.add_css_class(t.css());
            let icon = DrawingArea::new();
            icon.set_content_width(13);
            icon.set_content_height(13);
            icon.set_valign(gtk4::Align::Center);
            icon.set_draw_func(move |_, cr, w, h| {
                crate::ui::panels::tribe_icons::draw_tribe_icon(cr, t, false, w as f64, h as f64);
            });
            let h = Label::new(Some(&format!("{title}  {}", cards.len())));
            h.set_xalign(0.0);
            header.append(&icon);
            header.append(&h);
            self.list.append(&header);
        } else {
            let h = Label::new(Some(&format!("{title}  {}", cards.len())));
            h.add_css_class("bgt-mt-group");
            if let Some(t) = tribe {
                h.add_css_class(t.css());
            }
            h.set_xalign(0.0);
            self.list.append(&h);
        }
        for c in cards {
            self.list.append(&self.row(c, live));
        }
    }

    fn row(self: &Rc<Self>, c: &PoolCard, live: &Live) -> GtkBox {
        let row = GtkBox::new(Orientation::Horizontal, 5);
        row.add_css_class("bgt-mt-row");
        row.set_size_request(-1, ROW_H);
        let in_shop = live.shop.contains(&c.dbf_id);
        if in_shop {
            row.add_css_class("shop");
        }
        let tier = Label::new(Some(&c.tier.to_string()));
        tier.add_css_class("bgt-mt-row-tier");
        row.append(&tier);
        let name = Label::new(Some(&c.name));
        name.add_css_class("bgt-mt-name");
        name.set_xalign(0.0);
        name.set_hexpand(true);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        row.append(&name);
        if !c.is_spell {
            let stats = Label::new(Some(&format!("{}/{}", c.attack, c.health)));
            stats.add_css_class("bgt-mt-stats");
            row.append(&stats);
        }
        row.append(&self.art(&c.card_id));

        let tribes: Vec<&str> = c.tribes.iter().map(|t| t.name()).collect();
        let kind = if c.is_spell {
            tr("Tavern spell").to_string()
        } else if tribes.is_empty() {
            tr("Neutral").to_string()
        } else {
            tribes.join(" / ")
        };
        let shop = if in_shop { tr("  · in the tavern now") } else { "" };
        let stats = if c.is_spell { String::new() } else { format!(" {}/{}", c.attack, c.health) };
        self.hover_text(
            &row,
            trf("{} (tier {}, {}{}){}\n{}", &[&c.name, &c.tier, &kind, &stats, &shop, &c.text]),
        );
        self.hover_card(&row, c);
        row
    }

    /// Shows the full card (and its golden version) beside the panel.
    fn hover_card(self: &Rc<Self>, row: &GtkBox, c: &PoolCard) {
        let motion = EventControllerMotion::new();
        let weak = Rc::downgrade(self);
        let id = c.card_id.clone();
        let golden = c.golden_id.clone();
        let r = row.clone();
        motion.connect_enter(move |_, _, _| {
            if let Some(p) = weak.upgrade() {
                p.show_card(&r, &id, golden.as_deref());
            }
        });
        let weak = Rc::downgrade(self);
        motion.connect_leave(move |_| {
            if let Some(p) = weak.upgrade() {
                p.popup.hide_soon();
            }
        });
        row.add_controller(motion);
    }

    fn show_card(&self, _row: &GtkBox, id: &str, golden: Option<&str>) {
        if crate::ui::layer::edit_mode() {
            return;
        }
        let pop = &self.popup;
        pop.generation.set(pop.generation.get() + 1);
        if *pop.current.borrow() != id {
            *pop.current.borrow_mut() = id.to_string();
            pop.load(&pop.normal, id.to_string());
            match golden {
                Some(g) => {
                    pop.golden.set_visible(true);
                    pop.load(&pop.golden, format!("{g}_golden"));
                }
                None => pop.golden.set_visible(false),
            }
        }
        let Some(game) = GAME_GEOMETRY.lock().ok().and_then(|g| *g) else { return };
        // Work in 1080p units, matching layer.rs clamped panel position so the
        // popup ALWAYS sits cleanly beside the list and never over the cursor.
        let scale = crate::ui::layer::ui_scale().max(1) as f64;
        let k = scale * 1080.0 / game.height.max(1) as f64;
        let (ox, oy) = crate::ui::user_layout::offset("battlegrounds-tracker-minions");
        let GameAnchor::TopRight { right: base_r, y: base_y } = ANCHOR else { return };
        let game_w = game.width as f64 * 1080.0 / game.height.max(1) as f64;
        let panel_w = (self.window.width().max(WIDTH) as f64) * k;
        let panel_right = (base_r - ox).clamp(0.0, (game_w - panel_w).max(0.0));
        let cards = if golden.is_some() { 2.0 } else { 1.0 };
        let pop_w = (CARD_W as f64 * cards + 16.0) * k;
        let pop_h = (CARD_H as f64 + 12.0) * k;
        let gap = 22.0;

        // Prefer cleanly to the LEFT of the minion list panel; only flip right if
        // the user dragged the minion list all the way to the left edge.
        let mut right = panel_right + panel_w + gap;
        if right + pop_w > game_w - 8.0 {
            right = (panel_right - pop_w - gap).max(8.0);
        }

        // Steady calm vertical anchor beside the upper list so scrolling never
        // drags the preview card under the pointer.
        let panel_top = (base_y + oy).clamp(0.0, 880.0_f64);
        let y = (panel_top + 72.0).clamp(16.0, (1080.0 - pop_h - 16.0).max(16.0));
        game_anchor::place(&pop.window, &game, GameAnchor::TopRight { right, y });
        if !pop.window.is_visible() {
            game_anchor::refit(&pop.window);
        }
    }

    fn hover_text(self: &Rc<Self>, w: &GtkBox, text: String) {
        let motion = EventControllerMotion::new();
        let info = self.info.clone();
        motion.connect_enter(move |_, _, _| info.set_text(&text));
        w.add_controller(motion);
    }

    /// A strip of card art that fades into the row on the left.
    fn art(&self, card_id: &str) -> DrawingArea {
        let area = DrawingArea::new();
        area.set_content_width(ART_W);
        area.set_content_height(ROW_H - 4);
        let pix: Rc<RefCell<Option<gdk_pixbuf::Pixbuf>>> = Rc::new(RefCell::new(None));
        {
            let pix = Rc::clone(&pix);
            area.set_draw_func(move |_, cr, w, h| {
                let Some(p) = pix.borrow().clone() else { return };
                // Tiles have a blank block on the left (where deck
                // trackers print the cost); use only the art after it.
                let skip = (p.width() as f64 * 0.35).round();
                let (pw, ph) = (p.width() as f64 - skip, p.height() as f64);
                let k = (w as f64 / pw).max(h as f64 / ph);
                cr.save().ok();
                cr.rectangle(0.0, 0.0, w as f64, h as f64);
                cr.clip();
                cr.scale(k, k);
                let x = w as f64 / k - pw - skip;
                let y = (h as f64 / k - ph) / 2.0;
                cr.set_source_pixbuf(&p, x, y);
                cr.paint().ok();
                cr.restore().ok();
                let g = gtk4::cairo::LinearGradient::new(0.0, 0.0, w as f64 * 0.45, 0.0);
                g.add_color_stop_rgba(0.0, 0.11, 0.094, 0.075, 1.0);
                g.add_color_stop_rgba(1.0, 0.11, 0.094, 0.075, 0.0);
                cr.set_source(&g).ok();
                cr.rectangle(0.0, 0.0, w as f64, h as f64);
                cr.fill().ok();
            });
        }
        let card_art = Arc::clone(&self.card_art);
        let id = card_id.to_string();
        let weak = area.downgrade();
        glib::spawn_future_local(async move {
            if let Ok(path) = card_art.get(&id).await {
                if let Ok(p) = gdk_pixbuf::Pixbuf::from_file(&path) {
                    *pix.borrow_mut() = Some(p);
                    if let Some(a) = weak.upgrade() {
                        a.queue_draw();
                    }
                }
            }
        });
        area
    }
}

/// A view another panel asked for ("comps", "tier3", ...), opened on the
/// next tick.
static REQUEST: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Opens a view of the minion list (e.g. "comps" from the CG button), or
/// closes it when that view is already open.
pub fn request_view(spec: &str) {
    if let Ok(mut r) = REQUEST.lock() {
        *r = Some(spec.to_string());
    }
}

/// `BGT_MINIONS=0` turns the panel off.
fn forced_off() -> bool {
    std::env::var("BGT_MINIONS").is_ok_and(|v| v == "0") || crate::ui::user_layout::minions_hidden()
}

pub(crate) fn kw_pill_label(kw: Keyword) -> &'static str {
    tr(match kw {
        Keyword::Battlecry => "BC",
        Keyword::Deathrattle => "DR",
        Keyword::EndOfTurn => "EoT",
        Keyword::Rally => "Ra",
        Keyword::StartOfCombat => "SoC",
        Keyword::Avenge => "Av",
        Keyword::DivineShield => "DS",
        Keyword::Taunt => "Tnt",
        Keyword::Reborn => "Reb",
        Keyword::Magnetic => "Mag",
        Keyword::BloodGem => "Gem",
        Keyword::SpellSynergy => "Spl",
    })
}

fn clear(b: &GtkBox) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
}

const CSS: &str = r"
window.bgt-mt-window { background-color: transparent; }
window.bgt-mt-card-window { background-color: transparent; }
.bgt-mt-card { padding: 4px; background-color: rgba(22, 18, 14, 0.96); border: 1px solid rgba(148, 122, 82, 0.6); border-radius: 8px; }
.bgt-mt {
    background-color: rgba(22, 18, 14, 0.94);
    border: 1px solid rgba(148, 122, 82, 0.56);
    border-radius: 9px;
}
.bgt-mt-header {
    padding: 6px 6px 5px 6px;
    background-color: transparent;
    border-radius: 8px;
}
.bgt-mt-tier-row {
    padding: 0;
}
.bgt-mt-sub-row {
    padding: 1px 0;
}
.bgt-mt-vdiv {
    min-width: 1px;
    min-height: 16px;
    margin: 0 2px;
    background-color: rgba(148, 122, 82, 0.32);
}
.bgt-mt-tribe-coin {
    min-width: 23px;
    min-height: 23px;
    padding: 1px;
    border-radius: 99px;
    background-color: transparent;
    border: 1px solid transparent;
    transition: background-color 120ms ease, border-color 120ms ease;
}
.bgt-mt-tribe-coin:hover {
    background-color: rgba(227, 184, 87, 0.14);
    border-color: rgba(227, 184, 87, 0.55);
}
.bgt-mt-tribe-coin.active {
    background-color: rgba(227, 184, 87, 0.22);
    border-color: #e8be5f;
}
.bgt-mt-btn {
    font-size: 8.5pt;
    font-weight: bold;
    color: #d4c8b4;
    background-color: rgba(42, 35, 27, 0.85);
    border: 1px solid rgba(124, 102, 72, 0.34);
    border-radius: 5px;
    padding: 2px 4px;
    min-height: 21px;
    transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
}
.bgt-mt-btn:hover {
    background-color: rgba(62, 52, 39, 0.94);
    color: #fff6e6;
    border-color: rgba(196, 158, 92, 0.65);
}
.bgt-mt-btn.active {
    background-color: rgba(154, 114, 44, 0.72);
    border-color: #e8be5f;
    color: #ffffff;
}
.bgt-mt-tier {
    font-size: 9pt;
    padding: 2px 0;
    min-height: 22px;
}
.bgt-mt-tier.current {
    color: #f0c96a;
    border-bottom: 2px solid #e8be5f;
}
.bgt-mt-mode {
    font-size: 8pt;
    padding: 2px 7px;
    min-height: 22px;
}
.bgt-mt-kw {
    font-size: 7.4pt;
    padding: 1px 2px;
    min-height: 18px;
    color: #bdb09b;
    background-color: rgba(34, 28, 22, 0.75);
}
.bgt-mt-unknown { font-size: 8pt; color: #aca08c; padding: 2px 4px; font-style: italic; }
.bgt-mt-scroll { border-top: 1px solid rgba(148, 122, 82, 0.34); background-color: rgba(22, 18, 14, 0.96); }
.bgt-mt-scroll scrollbar { background-color: transparent; border: none; }
.bgt-mt-scroll scrollbar trough { background-color: transparent; min-width: 6px; }
.bgt-mt-scroll scrollbar slider { background-color: rgba(168, 145, 110, 0.38); min-width: 5px; min-height: 24px; border-radius: 99px; border: none; }
.bgt-mt-scroll scrollbar slider:hover { background-color: rgba(229, 188, 91, 0.72); }
.bgt-mt-group { font-size: 8.4pt; font-weight: bold; color: #e5bc5b; padding: 4px 8px 3px 8px;
                background-color: rgba(34, 28, 22, 0.96); }
.bgt-mt-row { padding: 0 0 0 8px; border-bottom: 1px solid rgba(148, 122, 82, 0.16);
              transition: background-color 110ms ease; }
.bgt-mt-row:hover { background-color: rgba(54, 46, 36, 0.95); }
.bgt-mt-row.shop { background-color: rgba(74, 60, 26, 0.90); }
.bgt-mt-row.shop .bgt-mt-name { color: #ffe399; }
.bgt-mt-row-tier { font-size: 8pt; font-weight: bold; color: #17130f; background-color: #d6ad58;
                   border-radius: 3px; min-width: 14px; padding: 0 3px; }
.bgt-mt-name { font-size: 9pt; color: #f2eadc; }
.bgt-mt-stats { font-size: 8pt; color: #cfc3af; }
.bgt-mt-note { font-size: 8pt; color: #aca08c; padding: 3px 8px; }
.bgt-mt-info { font-size: 8.2pt; color: #cfc3af; padding: 6px 8px; min-height: 44px;
               background-color: rgba(22, 18, 14, 0.96); border-top: 1px solid rgba(148, 122, 82, 0.34);
               border-radius: 0 0 8px 8px; }
.bgt-mt-comp { padding: 0 0 0 8px; min-height: 34px; border-bottom: 1px solid rgba(148, 122, 82, 0.16);
               transition: background-color 110ms ease; }
.bgt-mt-comp:hover { background-color: rgba(54, 46, 36, 0.95); }
.bgt-mt-comp.dim .bgt-mt-name { color: #8c806e; }
.bgt-mt-comp-tier { font-weight: bold; font-size: 8.8pt; min-width: 18px; border-radius: 4px; color: #17130f; background-color: #aca08c; }
.bgt-mt-comp-tier.tier-s { background-color: #e5bc5b; }
.bgt-mt-comp-tier.tier-a { background-color: #7bc47f; }
.bgt-mt-comp-tier.tier-b { background-color: #7db4cf; }
.bgt-mt-comp-tier.tier-c { background-color: #d9a062; }
.bgt-mt-comp-head { padding: 5px 8px; background-color: rgba(34, 28, 22, 0.96); }
.bgt-mt-comp-title { font-size: 9.8pt; font-weight: bold; color: #f2eadc; }
.bgt-mt-back { font-size: 8.8pt; font-weight: bold; color: #e5bc5b; padding: 4px 8px; }
.bgt-mt-back:hover { color: #ffffff; }
.bgt-mt-tribe.beast, .bgt-mt-group.beast { color: #9fd67a; }
.bgt-mt-tribe.demon, .bgt-mt-group.demon { color: #c98bff; }
.bgt-mt-tribe.dragon, .bgt-mt-group.dragon { color: #ff9b6a; }
.bgt-mt-tribe.elemental, .bgt-mt-group.elemental { color: #5ce1e6; }
.bgt-mt-tribe.mech, .bgt-mt-group.mech { color: #9cc7ff; }
.bgt-mt-tribe.murloc, .bgt-mt-group.murloc { color: #5cd67f; }
.bgt-mt-tribe.naga, .bgt-mt-group.naga { color: #7fb0ff; }
.bgt-mt-tribe.pirate, .bgt-mt-group.pirate { color: #e3b857; }
.bgt-mt-tribe.quilboar, .bgt-mt-group.quilboar { color: #f08e99; }
.bgt-mt-tribe.undead, .bgt-mt-group.undead { color: #c7d0d8; }
.bgt-mt-tribe.aberration, .bgt-mt-group.aberration { color: #b9e86a; }
.bgt-mt-tribe.active { color: #ffffff; }
";
