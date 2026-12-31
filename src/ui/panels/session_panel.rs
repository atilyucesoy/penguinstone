//! Battlegrounds Session panel shown ONLY on the first Battlegrounds lobby
//! screen (before queueing a game).
//!
//! Displays:
//! - Current MMR with a color-coded session delta marker next to it
//! - "New Session" reset button
//! - Heroes played this session with their finish (`#1`..`#8`)
//! - Hovering a hero finish pops up the final board you finished that game with

use crate::i18n::{tr, trf};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, CssProvider, EventControllerMotion, GestureClick, Label, Orientation, Picture,
    Window,
};

use crate::services::card_art::CardArtService;
use crate::services::mmr::{format_rating, GAME_GEOMETRY, MENU_VISIBLE};
use crate::services::session::{reset_session, session, SessionGame, SessionMinion, SESSION_REV};
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use crate::ui::panels::game_anchor::{self, GameAnchor};

/// Left middle of the Battlegrounds screen.
const ANCHOR: GameAnchor = GameAnchor::TopLeft {
    x: 24.0,
    y: 300.0,
};
const PANEL_W: i32 = 264;

/// Click-through hover popup displaying a finished game's final board.
struct SessionBoardPopup {
    window: Window,
    title: Label,
    minions_box: GtkBox,
    art: Arc<CardArtService>,
    generation: Cell<u64>,
}

impl SessionBoardPopup {
    fn new(art: Arc<CardArtService>) -> Self {
        let window = Window::builder()
            .title("Finished Battlegrounds Board")
            .decorated(false)
            .resizable(false)
            .build();
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("battlegrounds-tracker-session-board");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Right, false);
        window.set_anchor(Edge::Bottom, false);
        window.add_css_class("bgt-session-window");

        let outer = GtkBox::new(Orientation::Vertical, 6);
        outer.add_css_class("bgt-session");
        let title = Label::new(None);
        title.add_css_class("bgt-session-board-title");
        title.set_xalign(0.0);
        let minions_box = GtkBox::new(Orientation::Horizontal, 6);
        outer.append(&title);
        outer.append(&minions_box);
        window.set_child(Some(&outer));
        crate::ui::layer::set_click_through(&window, true);

        Self {
            window,
            title,
            minions_box,
            art,
            generation: Cell::new(0),
        }
    }

    fn show(self: &Rc<Self>, panel_window: &Window, row: &GtkBox, game_entry: &SessionGame) {
        if crate::ui::layer::edit_mode() {
            return;
        }
        self.generation.set(self.generation.get() + 1);
        self.title.set_text(&trf(
            "#{} {} — Final Board",
            &[&game_entry.placement, &game_entry.display_hero()],
        ));

        while let Some(c) = self.minions_box.first_child() {
            self.minions_box.remove(&c);
        }

        if game_entry.board.is_empty() {
            let empty = Label::new(Some(tr("No board recorded for this game.")));
            empty.add_css_class("bgt-session-note");
            self.minions_box.append(&empty);
        } else {
            for m in &game_entry.board {
                self.minions_box.append(&self.build_minion_tile(m));
            }
        }

        let Some(game) = GAME_GEOMETRY.lock().ok().and_then(|g| *g) else {
            return;
        };
        let scale = crate::ui::layer::ui_scale().max(1) as f64;
        let k = scale * 1080.0 / game.height.max(1) as f64;
        let (ox, oy) = crate::ui::user_layout::offset("battlegrounds-tracker-session");
        let GameAnchor::TopLeft {
            x: base_x,
            y: base_y,
        } = ANCHOR
        else {
            return;
        };
        let panel_left = base_x + ox;
        let panel_w = panel_window.width().max(PANEL_W) as f64 * k;
        let x = panel_left + panel_w + 10.0;
        let row_y = row
            .compute_point(panel_window, &gtk4::graphene::Point::new(0.0, 0.0))
            .map(|p| p.y() as f64)
            .unwrap_or(0.0);
        let y = (base_y + oy + row_y * k - 20.0).clamp(0.0, 920.0);

        game_anchor::place(&self.window, &game, GameAnchor::TopLeft { x, y });
        game_anchor::refit(&self.window);
    }

    fn build_minion_tile(&self, m: &SessionMinion) -> GtkBox {
        let tile = GtkBox::new(Orientation::Vertical, 2);
        tile.add_css_class("bgt-session-minion");
        if m.golden {
            tile.add_css_class("golden");
        }
        let pic = Picture::new();
        pic.set_size_request(54, 54);
        pic.set_can_shrink(true);
        pic.set_content_fit(gtk4::ContentFit::Cover);
        if !m.card_id.is_empty() {
            let cached = self.art.cache_path(&m.card_id);
            if cached.is_file() {
                pic.set_filename(Some(&cached));
            } else {
                let art = Arc::clone(&self.art);
                let id = m.card_id.clone();
                let weak = pic.downgrade();
                glib::spawn_future_local(async move {
                    if let Ok(path) = art.get(&id).await {
                        if let Some(p) = weak.upgrade() {
                            p.set_filename(Some(&path));
                        }
                    }
                });
            }
        }
        tile.append(&pic);

        let stats = Label::new(Some(&format!("{}/{}", m.attack, m.health)));
        stats.add_css_class("bgt-session-minion-stats");
        tile.append(&stats);

        let mut kw = String::new();
        if m.taunt {
            kw.push('🛡');
        }
        if m.divine_shield {
            kw.push('✦');
        }
        if m.reborn {
            kw.push('↻');
        }
        if m.venomous {
            kw.push('☠');
        }
        if !kw.is_empty() {
            let kw_lbl = Label::new(Some(&kw));
            kw_lbl.add_css_class("bgt-session-minion-kw");
            tile.append(&kw_lbl);
        }
        tile
    }

    fn hide_soon(self: &Rc<Self>) {
        let g = self.generation.get() + 1;
        self.generation.set(g);
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(120), move || {
            if let Some(p) = weak.upgrade() {
                if p.generation.get() == g {
                    p.window.set_visible(false);
                }
            }
        });
    }

    fn hide(&self) {
        self.generation.set(self.generation.get() + 1);
        self.window.set_visible(false);
    }
}

pub struct SessionPanel {
    window: Window,
    rating: Label,
    delta: Label,
    reset_btn: Label,
    games_box: GtkBox,
    art: Arc<CardArtService>,
    board_popup: Rc<SessionBoardPopup>,
    rev: Cell<u64>,
    placed_for: Cell<Option<(i32, i32, u32, u32)>>,
    last_games_len: RefCell<usize>,
    last_in_game: Cell<bool>,
}

impl SessionPanel {
    pub fn new() -> Rc<Self> {
        let art = Arc::new(CardArtService::new());
        let board_popup = Rc::new(SessionBoardPopup::new(Arc::clone(&art)));

        let window = Window::builder()
            .title("Battlegrounds Session")
            .decorated(false)
            .resizable(false)
            .build();
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("battlegrounds-tracker-session");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Right, false);
        window.set_anchor(Edge::Bottom, false);
        window.add_css_class("bgt-session-window");

        let outer = GtkBox::new(Orientation::Vertical, 6);
        outer.add_css_class("bgt-session");
        outer.set_size_request(PANEL_W, -1);

        let (root_box, min_btn) = crate::ui::zoom::wrap_collapsible(&window, &outer);

        // Header: Current MMR + Delta marker + New Session button (lobby only) + minimize
        let header = GtkBox::new(Orientation::Horizontal, 6);
        let rating = Label::new(Some("—"));
        rating.add_css_class("bgt-session-rating");
        rating.set_xalign(0.0);

        let delta = Label::new(None);
        delta.add_css_class("bgt-session-delta");
        delta.set_xalign(0.0);
        delta.set_hexpand(true);

        let reset_btn = Label::new(Some(tr("New Session")));
        reset_btn.add_css_class("bgt-session-reset");
        let click = GestureClick::new();
        click.connect_released(move |_, _, _, _| {
            reset_session();
        });
        reset_btn.add_controller(click);

        header.append(&rating);
        header.append(&delta);
        header.append(&reset_btn);
        header.append(&min_btn);
        outer.append(&header);

        let games_box = GtkBox::new(Orientation::Vertical, 3);
        outer.append(&games_box);

        window.set_child(Some(&root_box));

        let css = CssProvider::new();
        css.load_from_string(
            r#"
            window.bgt-session-window { background-color: transparent; }
            .bgt-session {
                padding: 9px 10px;
                background-color: rgba(22, 18, 14, 0.94);
                border: 1px solid rgba(148, 122, 82, 0.56);
                border-radius: 9px;
            }
            .bgt-session-rating {
                font-size: 13.5pt;
                font-weight: bold;
                color: #f2eadc;
                font-feature-settings: "tnum" 1;
            }
            .bgt-session-delta {
                font-size: 9.8pt;
                font-weight: bold;
                color: #aca08c;
                font-feature-settings: "tnum" 1;
            }
            .bgt-session-delta.up { color: #7bc47f; }
            .bgt-session-delta.down { color: #e07668; }
            .bgt-session-reset {
                font-size: 8.4pt;
                font-weight: bold;
                color: #e5bc5b;
                padding: 2px 8px;
                border-radius: 5px;
                background-color: rgba(148, 122, 82, 0.18);
                border: 1px solid rgba(148, 122, 82, 0.42);
                transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
            }
            .bgt-session-reset:hover {
                background-color: rgba(181, 134, 48, 0.38);
                border-color: #e5bc5b;
                color: #fff6e6;
            }
            .bgt-session-row {
                padding: 4px 7px;
                border-radius: 6px;
                background-color: rgba(38, 32, 25, 0.92);
                border: 1px solid rgba(148, 122, 82, 0.22);
                transition: background-color 120ms ease, border-color 120ms ease;
            }
            .bgt-session-row:hover {
                background-color: rgba(56, 47, 36, 0.96);
                border-color: rgba(196, 158, 92, 0.48);
            }
            .bgt-session-place {
                font-size: 9.2pt;
                font-weight: bold;
                min-width: 24px;
                color: #cfc3af;
                font-feature-settings: "tnum" 1;
            }
            .bgt-session-place.first { color: #e5bc5b; }
            .bgt-session-place.top4 { color: #7bc47f; }
            .bgt-session-place.bot4 { color: #e07668; }
            .bgt-session-hero { font-size: 9.2pt; color: #f2eadc; }
            .bgt-session-hero-pic { border: 1px solid rgba(148, 122, 82, 0.58); border-radius: 4px; }
            .bgt-session-note { font-size: 8.5pt; color: #aca08c; }
            .bgt-session-board-title { font-size: 9.8pt; font-weight: bold; color: #e5bc5b; }
            .bgt-session-minion {
                padding: 3px;
                border-radius: 6px;
                background-color: rgba(38, 32, 25, 0.96);
                border: 1px solid rgba(148, 122, 82, 0.45);
            }
            .bgt-session-minion.golden { border-color: #e5bc5b; }
            .bgt-session-minion-stats {
                font-size: 9pt;
                font-weight: bold;
                color: #f2eadc;
                font-feature-settings: "tnum" 1;
            }
            .bgt-session-minion-kw { font-size: 8pt; color: #e5bc5b; }
            "#,
        );
        gtk4::style_context_add_provider_for_display(
            &WidgetExt::display(&window),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        let panel = Rc::new(Self {
            window,
            rating,
            delta,
            reset_btn,
            games_box,
            art,
            board_popup,
            rev: Cell::new(u64::MAX),
            placed_for: Cell::new(None),
            last_games_len: RefCell::new(usize::MAX),
            last_in_game: Cell::new(false),
        });
        let weak = Rc::downgrade(&panel);
        glib::timeout_add_local(Duration::from_millis(600), move || match weak.upgrade() {
            Some(p) => {
                p.tick();
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });
        panel
    }

    fn tick(&self) {
        if std::env::var("BGT_SESSION").is_ok_and(|v| v == "0") {
            self.window.set_visible(false);
            self.board_popup.hide();
            return;
        }
        let game = GAME_GEOMETRY.lock().ok().and_then(|g| *g);
        let in_constructed = crate::ui::constructed_overlay::is_constructed_active();
        let in_bg_game = crate::services::minion_pool::live().in_game;
        let mem = crate::services::hs_memory::view();
        let mem_blocks_bg_game = mem.ok
            && mem
                .scene
                .is_some_and(|s| s != crate::services::hs_memory::SCENE_GAMEPLAY);
        let on_bg_lobby = if mem.ok && mem.scene.is_some() {
            mem.scene == Some(crate::services::hs_memory::SCENE_BATTLEGROUNDS_MENU)
        } else {
            MENU_VISIBLE.load(Ordering::Relaxed)
        };
        let preview_bg =
            crate::ui::preview::active_mode() == crate::ui::preview::PreviewMode::Battlegrounds;
        let show_in_game = in_bg_game
            && !mem_blocks_bg_game
            && (crate::ui::user_layout::bg_session_in_game() || preview_bg);
        let show_on_lobby = on_bg_lobby && !in_bg_game;
        let Some(game) = game.filter(|_| (show_on_lobby || show_in_game || preview_bg) && !in_constructed) else {
            if self.window.is_visible() {
                self.window.set_visible(false);
                self.board_popup.hide();
            }
            self.placed_for.set(None);
            return;
        };

        // "New Session" button is ONLY shown on the first BG lobby screen (never inside a BG game).
        self.reset_btn.set_visible(show_on_lobby);

        let rev = SESSION_REV
            .load(Ordering::Relaxed)
            .wrapping_add(crate::ui::user_layout::rev().wrapping_mul(10_007));
        let key = Some((game.x, game.y, game.width, game.height));
        let in_game_changed = self.last_in_game.replace(show_in_game) != show_in_game;
        if rev == self.rev.get() && key == self.placed_for.get() && !in_game_changed {
            return;
        }
        self.rev.set(rev);
        self.placed_for.set(key);

        let s = session();
        // Current MMR + difference marker right next to it
        self.delta.remove_css_class("up");
        self.delta.remove_css_class("down");
        if let Some(ref cur) = s.current {
            self.rating.set_text(&format_rating(cur.rating));
            if let Some(d) = s.delta() {
                if d > 0 {
                    self.delta.set_text(&format!("(+{d})"));
                    self.delta.add_css_class("up");
                } else if d < 0 {
                    self.delta.set_text(&format!("({d})"));
                    self.delta.add_css_class("down");
                } else {
                    self.delta.set_text("(±0)");
                }
            } else {
                self.delta.set_text("");
            }
        } else {
            self.rating.set_text(tr("BG Session"));
            self.delta.set_text("");
        }

        // Rebuild hero finish rows (newest first)
        while let Some(c) = self.games_box.first_child() {
            self.games_box.remove(&c);
        }

        if !s.games_log.is_empty() {
            for g_entry in s.games_log.iter().rev().take(8) {
                let row = GtkBox::new(Orientation::Horizontal, 6);
                row.add_css_class("bgt-session-row");

                let place = Label::new(Some(&format!("#{}", g_entry.placement)));
                place.add_css_class("bgt-session-place");
                if g_entry.placement == 1 {
                    place.add_css_class("first");
                } else if g_entry.placement <= 4 {
                    place.add_css_class("top4");
                } else {
                    place.add_css_class("bot4");
                }
                row.append(&place);

                if !g_entry.hero_card_id.is_empty() {
                    let pic = Picture::new();
                    pic.set_size_request(30, 30);
                    pic.set_can_shrink(true);
                    pic.set_halign(gtk4::Align::Start);
                    pic.set_valign(gtk4::Align::Center);
                    pic.set_hexpand(false);
                    pic.set_vexpand(false);
                    pic.set_content_fit(gtk4::ContentFit::Cover);
                    pic.add_css_class("bgt-session-hero-pic");
                    let cached = self.art.cache_path(&g_entry.hero_card_id);
                    if cached.is_file() {
                        if let Ok(pb) =
                            gdk4::gdk_pixbuf::Pixbuf::from_file_at_scale(&cached, 30, 30, true)
                        {
                            pic.set_paintable(Some(&gdk4::Texture::for_pixbuf(&pb)));
                        }
                    } else {
                        let art = Arc::clone(&self.art);
                        let id = g_entry.hero_card_id.clone();
                        let weak = pic.downgrade();
                        glib::spawn_future_local(async move {
                            if let Ok(path) = art.get(&id).await {
                                if let (Some(p), Ok(pb)) = (
                                    weak.upgrade(),
                                    gdk4::gdk_pixbuf::Pixbuf::from_file_at_scale(
                                        &path, 30, 30, true,
                                    ),
                                ) {
                                    p.set_paintable(Some(&gdk4::Texture::for_pixbuf(&pb)));
                                }
                            }
                        });
                    }
                    row.append(&pic);
                }

                let hero = Label::new(Some(g_entry.display_hero()));
                hero.add_css_class("bgt-session-hero");
                hero.set_xalign(0.0);
                hero.set_hexpand(true);
                hero.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                row.append(&hero);

                let motion = EventControllerMotion::new();
                {
                    let pop = Rc::clone(&self.board_popup);
                    let win = self.window.clone();
                    let r = row.clone();
                    let entry_clone = g_entry.clone();
                    motion.connect_enter(move |_, _, _| {
                        pop.show(&win, &r, &entry_clone);
                    });
                }
                {
                    let pop = Rc::clone(&self.board_popup);
                    motion.connect_leave(move |_| {
                        pop.hide_soon();
                    });
                }
                row.add_controller(motion);
                self.games_box.append(&row);
            }
        } else if !s.placements.is_empty() {
            // Backwards compatibility for legacy placement-only sessions
            for &p in s.placements.iter().rev() {
                let row = GtkBox::new(Orientation::Horizontal, 6);
                row.add_css_class("bgt-session-row");
                let place = Label::new(Some(&format!("#{p}")));
                place.add_css_class("bgt-session-place");
                if p == 1 {
                    place.add_css_class("first");
                } else if p <= 4 {
                    place.add_css_class("top4");
                } else {
                    place.add_css_class("bot4");
                }
                let lbl = Label::new(Some(tr("Battlegrounds Game")));
                lbl.add_css_class("bgt-session-hero");
                lbl.set_xalign(0.0);
                row.append(&place);
                row.append(&lbl);
                self.games_box.append(&row);
            }
        } else {
            let empty = Label::new(Some(tr("No games yet in this session.")));
            empty.add_css_class("bgt-session-note");
            empty.set_xalign(0.0);
            self.games_box.append(&empty);
        }

        let count = s.games_log.len().min(8).max(s.placements.len().min(8));
        let len_changed = *self.last_games_len.borrow() != count;
        *self.last_games_len.borrow_mut() = count;

        game_anchor::place(&self.window, &game, ANCHOR);
        if !self.window.is_visible() || len_changed {
            game_anchor::refit(&self.window);
        }
    }
}
