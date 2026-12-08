//! Session panel: today's games, top-4 wins/losses, average placement and
//! rating change (from the 8000+ leaderboard), on the right of the game.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, CssProvider, Label, Orientation, Window};

use crate::services::mmr::{format_rating, GAME_GEOMETRY};
use crate::services::session::{session, SESSION_REV};
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use crate::ui::panels::game_anchor::{self, GameAnchor};

/// Right side of the game, below the Lobby MMR box.
const ANCHOR: GameAnchor = GameAnchor::TopRight { right: 12.0, y: 680.0 };

pub struct SessionPanel {
    window: Window,
    title: Label,
    rating: Label,
    record: Label,
    note: Label,
    rev: Cell<u64>,
    placed_for: Cell<Option<(i32, i32, u32, u32)>>,
}

impl SessionPanel {
    pub fn new() -> Rc<Self> {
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
        window.set_anchor(Edge::Right, true);
        window.set_anchor(Edge::Left, false);
        window.set_anchor(Edge::Bottom, false);
        window.add_css_class("bgt-session-window");

        let outer = GtkBox::new(Orientation::Vertical, 3);
        outer.add_css_class("bgt-session");
        let title = Label::new(None);
        title.add_css_class("bgt-session-title");
        let rating = Label::new(None);
        rating.add_css_class("bgt-session-rating");
        let record = Label::new(None);
        record.add_css_class("bgt-session-record");
        let note = Label::new(None);
        note.add_css_class("bgt-session-note");
        for l in [&title, &rating, &record, &note] {
            l.set_xalign(0.0);
            outer.append(l);
        }
        window.set_child(Some(&outer));

        let css = CssProvider::new();
        css.load_from_string(
            r"
            window.bgt-session-window { background-color: rgb(20, 16, 28); }
            .bgt-session { padding: 8px 14px; background-color: rgb(20, 16, 28); border: 2px solid #8a6d3b; }
            .bgt-session-title { font-size: 11pt; font-weight: bold; color: #e0b44c; }
            .bgt-session-rating { font-size: 14pt; font-weight: bold; color: #f4ead5; }
            .bgt-session-rating.up { color: #7fdc8a; }
            .bgt-session-rating.down { color: #ff7b72; }
            .bgt-session-record { font-size: 11pt; color: #d8d0e6; }
            .bgt-session-note { font-size: 9pt; color: #8f8899; }
            ",
        );
        gtk4::style_context_add_provider_for_display(
            &WidgetExt::display(&window),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        // Clicks pass through to the game (except in layout mode).
        crate::ui::layer::set_click_through(&window, true);

        let panel = Rc::new(Self {
            window,
            title,
            rating,
            record,
            note,
            rev: Cell::new(u64::MAX),
            placed_for: Cell::new(None),
        });
        let weak = Rc::downgrade(&panel);
        glib::timeout_add_local(Duration::from_secs(1), move || match weak.upgrade() {
            Some(p) => {
                p.tick();
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });
        panel
    }

    fn tick(&self) {
        if std::env::var("BGT_SESSION").map(|v| v == "0").unwrap_or(false) {
            return;
        }
        let game = GAME_GEOMETRY.lock().ok().and_then(|g| *g);
        let in_constructed = crate::ui::constructed_overlay::is_constructed_active();
        let in_bg = crate::services::minion_pool::live().in_game
            || crate::services::mmr::MENU_VISIBLE.load(Ordering::Relaxed);
        let Some(game) = game.filter(|_| in_bg && !in_constructed) else {
            self.window.set_visible(false);
            self.placed_for.set(None);
            return;
        };
        let rev = SESSION_REV.load(Ordering::Relaxed);
        let key = Some((game.x, game.y, game.width, game.height));
        if rev == self.rev.get() && key == self.placed_for.get() {
            return;
        }
        self.rev.set(rev);
        self.placed_for.set(key);

        let s = session();
        if s.games() == 0 && s.current.is_none() {
            self.window.set_visible(false);
            return;
        }
        self.title.set_text(&format!(
            "Today · {} game{}",
            s.games(),
            if s.games() == 1 { "" } else { "s" }
        ));

        self.rating.remove_css_class("up");
        self.rating.remove_css_class("down");
        match (&s.start, &s.current, s.delta()) {
            (Some(a), Some(b), Some(d)) => {
                self.rating.set_text(&format!(
                    "{} → {}   {}{}",
                    format_rating(a.rating),
                    format_rating(b.rating),
                    if d > 0 { "+" } else { "" },
                    d
                ));
                if d > 0 {
                    self.rating.add_css_class("up");
                } else if d < 0 {
                    self.rating.add_css_class("down");
                }
            }
            _ => self.rating.set_text("Rating: not on the 8,000+ leaderboard"),
        }

        let avg = s.avg_placement().map(|a| format!(" · avg {:.1}", a)).unwrap_or_default();
        let firsts = if s.firsts() > 0 { format!(" · 1st ×{}", s.firsts()) } else { String::new() };
        self.record.set_text(&format!("Top 4: {} W – {} L{}{}", s.wins(), s.losses(), firsts, avg));

        let mut note = Vec::new();
        match &s.current {
            Some(c) if c.from_menu() => {
                if let Some(d) = s.last_change {
                    note.push(format!("last game {}{}", if d > 0 { "+" } else { "" }, d));
                }
                if let Some(lb) = &s.leaderboard {
                    note.push(format!("{} #{} on leaderboard", lb.region, lb.rank));
                }
            }
            Some(c) => note.push(format!(
                "{} #{} · leaderboard as of {} (menu not read yet)",
                c.region,
                c.rank,
                c.at.map(|t| t.format("%H:%M").to_string()).unwrap_or_default()
            )),
            None => {}
        }
        self.note.set_text(&note.join(" · "));
        self.note.set_visible(!note.is_empty());

        game_anchor::place(&self.window, &game, ANCHOR);
        game_anchor::refit(&self.window);
    }
}
