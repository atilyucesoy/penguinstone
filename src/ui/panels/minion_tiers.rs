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

/// Right of the board, under the control bar (1080p units).
const ANCHOR: GameAnchor = GameAnchor::TopRight { right: 8.0, y: 56.0 };
/// Panel width in 1080p-ish logical pixels.
const WIDTH: i32 = 290;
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
        let header = GtkBox::new(Orientation::Vertical, 3);
        header.add_css_class("bgt-mt-header");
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
        let live = minion_pool::live();
        let show = live.in_game
            && !in_menu
            && !in_constructed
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
        let rev = LIVE_REV.load(Ordering::Relaxed);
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
            Tribe::REAL.iter().find(|x| x.name() == t).map(|x| View::Tribe(*x))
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
        let key = format!(
            "{:?}|{:?}|{}|{}|{}",
            self.view.get(),
            live.tribes,
            live.tier,
            max_tier,
            use_text
        );
        if *self.header_key.borrow() == key {
            return false;
        }
        *self.header_key.borrow_mut() = key;
        clear(&self.header);
        let current = self.view.get();

        // Tiers + spells + comps.
        let row = GtkBox::new(Orientation::Horizontal, 3);
        let title = Label::new(Some("Tier"));
        title.add_css_class("bgt-mt-title");
        row.append(&title);
        for t in 1..=max_tier {
            let b = self.button(&t.to_string(), &format!("Tavern tier {t} minions"), View::Tier(t), current);
            b.add_css_class("bgt-mt-tier");
            if t == live.tier {
                b.add_css_class("current");
            }
            row.append(&b);
        }
        let spacer = Label::new(None);
        spacer.set_hexpand(true);
        row.append(&spacer);
        row.append(&self.button("Spells", "Tavern spells", View::Spells, current));
        row.append(&self.button("Comps", "Comp guides with their minions", View::Comps, current));
        self.header.append(&row);

        // Lobby tribes.
        let row = GtkBox::new(Orientation::Horizontal, 3);
        let title = Label::new(Some("Tribes"));
        title.add_css_class("bgt-mt-title");
        row.append(&title);
        let shown: Vec<Tribe> = if live.tribes.is_empty() { Vec::new() } else { live.tribes.clone() };
        for t in &shown {
            if use_text {
                let b = self.button(t.short(), t.name(), View::Tribe(*t), current);
                b.add_css_class("bgt-mt-tribe");
                b.add_css_class(t.css());
                row.append(&b);
            } else {
                let b = self.tribe_icon_button(*t, current);
                row.append(&b);
            }
        }
        let missing = minion_pool::LOBBY_TRIBES.saturating_sub(shown.len());
        if missing > 0 {
            let q = Label::new(Some(&"?".repeat(missing.min(5))));
            q.add_css_class("bgt-mt-unknown");
            if !crate::ui::layer::using_x11() {
                q.set_tooltip_text(Some("Tribes not seen in the tavern yet"));
            }
            row.append(&q);
        }
        let spacer = Label::new(None);
        spacer.set_hexpand(true);
        row.append(&spacer);
        let mode_btn = Label::new(Some(if use_text { "❖" } else { "Aa" }));
        mode_btn.add_css_class("bgt-mt-btn");
        mode_btn.add_css_class("bgt-mt-kw");
        if !crate::ui::layer::using_x11() {
            mode_btn.set_tooltip_text(Some(if use_text {
                "Switch tribes to Hearthstone-style symbols"
            } else {
                "Switch tribes back to text labels"
            }));
        }
        {
            let weak = Rc::downgrade(self);
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                let next = !crate::ui::user_layout::tribe_text_labels();
                crate::ui::user_layout::set_tribe_text_labels(next);
                if let Some(p) = weak.upgrade() {
                    let live = minion_pool::live();
                    p.build_header(&live);
                    p.build_list(&live);
                    game_anchor::refit(&p.window);
                }
            });
            mode_btn.add_controller(click);
        }
        row.append(&mode_btn);
        self.header.append(&row);

        // Keywords.
        let row = GtkBox::new(Orientation::Horizontal, 3);
        for k in Keyword::ALL {
            let b = self.button(k.short(), k.name(), View::Keyword(k), current);
            b.add_css_class("bgt-mt-kw");
            row.append(&b);
        }
        self.header.append(&row);
        true
    }

    fn button(self: &Rc<Self>, text: &str, tip: &str, v: View, current: Option<View>) -> Label {
        let b = Label::new(Some(text));
        b.add_css_class("bgt-mt-btn");
        // On X11 override-redirect overlays (GNOME Wayland/XWayland), GTK4's
        // GtkTooltipWindow steals pointer grabs and prevents clicks from firing.
        if !crate::ui::layer::using_x11() {
            b.set_tooltip_text(Some(tip));
        } else {
            let info = self.info.clone();
            let tip_s = tip.to_string();
            let motion = EventControllerMotion::new();
            motion.connect_enter(move |_, _, _| {
                if info.is_visible() {
                    info.set_text(&tip_s);
                }
            });
            b.add_controller(motion);
        }
        if current == Some(v) || matches!((current, v), (Some(View::Comp(_)), View::Comps)) {
            b.add_css_class("active");
        }
        let click = GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_released(move |_, _, _, _| {
            if let Some(p) = weak.upgrade() {
                p.toggle(v);
            }
        });
        b.add_controller(click);
        b
    }

    fn tribe_icon_button(self: &Rc<Self>, tribe: Tribe, current: Option<View>) -> GtkBox {
        let v = View::Tribe(tribe);
        let active = current == Some(v);
        let btn = GtkBox::new(Orientation::Horizontal, 0);
        btn.add_css_class("bgt-mt-btn");
        btn.add_css_class("bgt-mt-tribe");
        btn.add_css_class("bgt-mt-tribe-icon");
        btn.add_css_class(tribe.css());
        if active {
            btn.add_css_class("active");
        }
        let area = DrawingArea::new();
        area.set_content_width(16);
        area.set_content_height(16);
        area.set_draw_func(move |_, cr, w, h| {
            crate::ui::panels::tribe_icons::draw_tribe_icon(cr, tribe, active, w as f64, h as f64);
        });
        btn.append(&area);

        if !crate::ui::layer::using_x11() {
            btn.set_tooltip_text(Some(tribe.name()));
        } else {
            let info = self.info.clone();
            let tip_s = tribe.name().to_string();
            let motion = EventControllerMotion::new();
            motion.connect_enter(move |_, _, _| {
                if info.is_visible() {
                    info.set_text(&tip_s);
                }
            });
            btn.add_controller(motion);
        }

        let click = GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_released(move |_, _, _, _| {
            if let Some(p) = weak.upgrade() {
                p.toggle(v);
            }
        });
        btn.add_controller(click);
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
        self.info.set_text("Hover a minion to see its text.");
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
                    self.note("All tribes are listed until the lobby's five have been seen.");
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
                self.group("All tribes", Some(Tribe::All), &all, live);
                let neutral: Vec<&PoolCard> = minions().filter(|c| c.tier == t && c.is_neutral()).collect();
                self.group("Neutral", None, &neutral, live);
                let spells: Vec<&PoolCard> = pool.cards.iter().filter(|c| c.is_spell && c.tier == t).collect();
                self.group("Tavern spells", None, &spells, live);
            }
            View::Tribe(tribe) => {
                for t in 1..=max_tier {
                    let cards: Vec<&PoolCard> = minions()
                        .filter(|c| c.tier == t && (c.tribes.contains(&tribe) || c.tribes.contains(&Tribe::All)))
                        .collect();
                    self.group(&format!("Tier {t}"), None, &cards, live);
                }
            }
            View::Keyword(k) => {
                for t in 1..=max_tier {
                    let cards: Vec<&PoolCard> = minions().filter(|c| c.tier == t && c.keywords.contains(&k)).collect();
                    self.group(&format!("Tier {t}"), None, &cards, live);
                }
            }
            View::Spells => {
                for t in 1..=max_tier {
                    let cards: Vec<&PoolCard> = pool.cards.iter().filter(|c| c.is_spell && c.tier == t).collect();
                    self.group(&format!("Tier {t}"), None, &cards, live);
                }
            }
            View::Comps => self.comps_list(live),
            View::Comp(id) => self.comp_detail(id, live),
        }
    }

    fn comps_list(self: &Rc<Self>, live: &Live) {
        let Ok(vm) = self.comps.read() else { return };
        if !vm.is_loaded() {
            self.note(if vm.has_error() { "Comp guides couldn't be loaded." } else { "Loading comp guides…" });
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
                self.section("Tribes not in this lobby");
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
            let tribe = Label::new(Some(&format!("{} · {}", g.tribe, g.difficulty)));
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
            self.note("This comp guide is gone.");
            return;
        };
        let back = Label::new(Some("‹ All comps"));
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
        let sub = Label::new(Some(&format!("{} · {}", g.tribe, g.difficulty)));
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
        self.group("Core", None, &cards(&g.core_cards), live);
        self.group("Add-ons", None, &cards(&g.addon_cards), live);
        for (title, text) in [
            ("When to commit", &g.when_to_commit),
            ("How to play", &g.how_to_play),
            ("Enablers", &g.common_enablers),
        ] {
            if !text.trim().is_empty() {
                self.section(title);
                self.note(text.trim());
            }
        }
        self.info.set_text(&format!("{}: {}", g.name, g.difficulty));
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
            "Tavern spell".to_string()
        } else if tribes.is_empty() {
            "Neutral".to_string()
        } else {
            tribes.join(" / ")
        };
        let shop = if in_shop { "  · in the tavern now" } else { "" };
        let stats = if c.is_spell { String::new() } else { format!(" {}/{}", c.attack, c.health) };
        self.hover_text(
            &row,
            format!("{} (tier {}, {}{}){}\n{}", c.name, c.tier, kind, stats, shop, c.text),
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

    fn show_card(&self, row: &GtkBox, id: &str, golden: Option<&str>) {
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
        // Work in 1080p units, like the panel anchors.
        let scale = crate::ui::layer::ui_scale().max(1) as f64;
        let k = scale * 1080.0 / game.height.max(1) as f64;
        let (ox, oy) = crate::ui::user_layout::offset("battlegrounds-tracker-minions");
        let GameAnchor::TopRight { right: base_r, y: base_y } = ANCHOR else { return };
        let panel_right = base_r - ox;
        let panel_w = self.window.width() as f64 * k;
        let cards = if golden.is_some() { 2.0 } else { 1.0 };
        let pop_w = (CARD_W as f64 * cards + 12.0) * k;
        let pop_h = (CARD_H as f64 + 8.0) * k;
        let game_w = game.width as f64 * 1080.0 / game.height.max(1) as f64;
        let mut right = panel_right + panel_w + 6.0;
        if right + pop_w > game_w {
            // No room on the left: go right of the panel.
            right = (panel_right - pop_w - 6.0).max(0.0);
        }
        let row_y = row
            .compute_point(&self.window, &gtk4::graphene::Point::new(0.0, 0.0))
            .map(|p| p.y() as f64)
            .unwrap_or(0.0);
        let y = (base_y + oy + row_y * k - pop_h / 3.0).clamp(0.0, (1080.0 - pop_h).max(0.0));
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
                g.add_color_stop_rgba(0.0, 0.11, 0.09, 0.15, 1.0);
                g.add_color_stop_rgba(1.0, 0.11, 0.09, 0.15, 0.0);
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

fn clear(b: &GtkBox) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
}

const CSS: &str = r"
window.bgt-mt-window { background-color: rgb(28, 23, 38); }
window.bgt-mt-card-window { background-color: rgb(20, 16, 28); }
.bgt-mt-card { padding: 4px; background-color: rgb(20, 16, 28); border: 2px solid #8a6d3b; }
.bgt-mt { background-color: rgb(28, 23, 38); border: 2px solid #8a6d3b; }
.bgt-mt-header { padding: 5px 6px; background-color: rgb(20, 16, 28); }
.bgt-mt-title { font-size: 8pt; color: #8f86a0; min-width: 34px; }
.bgt-mt-btn { font-size: 9pt; font-weight: bold; color: #c9c0d8; background-color: rgb(48, 40, 64);
              padding: 1px 5px; min-width: 14px; }
.bgt-mt-btn:hover { background-color: rgb(72, 60, 96); color: #ffffff; }
.bgt-mt-btn.active { background-color: #8a6d3b; color: #ffffff; }
.bgt-mt-tier.current { color: #ffd978; border-bottom: 2px solid #ffd978; }
.bgt-mt-kw { padding: 1px 3px; font-size: 8pt; }
.bgt-mt-unknown { font-size: 9pt; color: #6f6680; padding: 1px 4px; }
.bgt-mt-scroll { border-top: 1px solid #4a3d5e; background-color: rgb(28, 23, 38); }
.bgt-mt-scroll scrollbar { background-color: rgb(20, 16, 28); border: none; }
.bgt-mt-scroll scrollbar slider { background-color: #6b5a86; min-width: 5px; border-radius: 0; border: none; }
.bgt-mt-scroll scrollbar slider:hover { background-color: #8a6d3b; }
.bgt-mt-group { font-size: 9pt; font-weight: bold; color: #ffd978; padding: 4px 6px 2px 6px;
                background-color: rgb(36, 29, 50); }
.bgt-mt-row { padding: 0 0 0 6px; border-bottom: 1px solid rgb(40, 33, 54); }
.bgt-mt-row:hover { background-color: rgb(46, 38, 62); }
.bgt-mt-row.shop { background-color: rgb(58, 48, 22); }
.bgt-mt-row.shop .bgt-mt-name { color: #ffe08a; }
.bgt-mt-row-tier { font-size: 8pt; font-weight: bold; color: #1c1626; background-color: #c9a75a;
                   min-width: 12px; padding: 0 2px; }
.bgt-mt-name { font-size: 9pt; color: #e8e2f2; }
.bgt-mt-stats { font-size: 8pt; color: #a99fbb; }
.bgt-mt-note { font-size: 8pt; color: #b8aecb; padding: 3px 8px; }
.bgt-mt-info { font-size: 8pt; color: #d8d0e6; padding: 5px 8px; min-height: 44px;
               background-color: rgb(20, 16, 28); border-top: 1px solid #4a3d5e; }
.bgt-mt-comp { padding: 0 0 0 6px; min-height: 34px; border-bottom: 1px solid rgb(40, 33, 54); }
.bgt-mt-comp:hover { background-color: rgb(46, 38, 62); }
.bgt-mt-comp.dim .bgt-mt-name { color: #7d7490; }
.bgt-mt-comp-tier { font-weight: bold; font-size: 9pt; min-width: 16px; color: #1c1626; background-color: #9a93a6; }
.bgt-mt-comp-tier.tier-s { background-color: #ff7f50; }
.bgt-mt-comp-tier.tier-a { background-color: #ffb347; }
.bgt-mt-comp-tier.tier-b { background-color: #ffd978; }
.bgt-mt-comp-tier.tier-c { background-color: #b5d99c; }
.bgt-mt-comp-head { padding: 4px 6px; background-color: rgb(36, 29, 50); }
.bgt-mt-comp-title { font-size: 10pt; font-weight: bold; color: #f2ead8; }
.bgt-mt-back { font-size: 9pt; font-weight: bold; color: #ffd978; padding: 4px 6px; }
.bgt-mt-back:hover { color: #ffffff; }
.bgt-mt-tribe.beast, .bgt-mt-group.beast { color: #9fd67a; }
.bgt-mt-tribe.demon, .bgt-mt-group.demon { color: #c98bff; }
.bgt-mt-tribe.dragon, .bgt-mt-group.dragon { color: #ff9b6a; }
.bgt-mt-tribe.elemental, .bgt-mt-group.elemental { color: #ffb2e0; }
.bgt-mt-tribe.mech, .bgt-mt-group.mech { color: #9cc7ff; }
.bgt-mt-tribe.murloc, .bgt-mt-group.murloc { color: #6fe0d0; }
.bgt-mt-tribe.naga, .bgt-mt-group.naga { color: #7fb0ff; }
.bgt-mt-tribe.pirate, .bgt-mt-group.pirate { color: #ffd36a; }
.bgt-mt-tribe.quilboar, .bgt-mt-group.quilboar { color: #ff8fa0; }
.bgt-mt-tribe.undead, .bgt-mt-group.undead { color: #c7d0d8; }
.bgt-mt-tribe.aberration, .bgt-mt-group.aberration { color: #b9e86a; }
.bgt-mt-tribe.active { color: #ffffff; }
.bgt-mt-tribe-icon { padding: 1px 4px; }
";
