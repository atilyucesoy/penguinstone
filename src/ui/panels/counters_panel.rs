//! Counters strip: lingering buffs and economy (Blood Gems, tavern spells,
//! gold next turn, fodders in the next refresh, ...) plus "this game"
//! tallies, across the top of the game. Only non-zero counters show.

use crate::i18n::tr;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, CssProvider, Label, Orientation, Window};

use crate::services::mmr::GAME_GEOMETRY;
use crate::services::session::{counters, CounterKind, COUNTERS_REV};
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use crate::ui::panels::game_anchor::{self, GameAnchor};

/// Just right of the board's left edge, in the dark strip above the board.
const ANCHOR: GameAnchor = GameAnchor::TopLeft { x: 320.0, y: 4.0 };

pub struct CountersPanel {
    window: Window,
    buffs: GtkBox,
    tallies: GtkBox,
    rev: Cell<u64>,
    placed_for: Cell<Option<(i32, i32, u32, u32)>>,
}

impl CountersPanel {
    pub fn new() -> Rc<Self> {
        let window = Window::builder()
            .title("Battlegrounds Counters")
            .decorated(false)
            .resizable(false)
            .build();
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("battlegrounds-tracker-counters");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Right, false);
        window.set_anchor(Edge::Bottom, false);
        window.add_css_class("bgt-counters-window");

        let outer = GtkBox::new(Orientation::Vertical, 1);
        outer.add_css_class("bgt-counters");
        let buffs = GtkBox::new(Orientation::Horizontal, 8);
        let tallies = GtkBox::new(Orientation::Horizontal, 7);
        outer.append(&buffs);
        outer.append(&tallies);
        window.set_child(Some(&outer));

        let css = CssProvider::new();
        css.load_from_string(
            r#"
            window.bgt-counters-window { background-color: transparent; }
            .bgt-counters {
                padding: 4px 9px;
                background-color: rgba(22, 18, 14, 0.94);
                border: 1px solid rgba(148, 122, 82, 0.56);
                border-radius: 7px;
            }
            .bgt-counter-label { font-size: 8.5pt; color: #cfc3af; }
            .bgt-counter-value { font-size: 9pt; font-weight: bold; color: #e5bc5b; font-feature-settings: "tnum" 1; }
            .bgt-tally-label { font-size: 7.8pt; color: #aca08c; }
            .bgt-tally-value { font-size: 8.2pt; font-weight: bold; color: #f2eadc; font-feature-settings: "tnum" 1; }
            "#,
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
            buffs,
            tallies,
            rev: Cell::new(u64::MAX),
            placed_for: Cell::new(None),
        });
        let weak = Rc::downgrade(&panel);
        glib::timeout_add_local(Duration::from_millis(400), move || match weak.upgrade() {
            Some(p) => {
                p.tick();
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });
        panel
    }

    fn tick(&self) {
        let game = GAME_GEOMETRY.lock().ok().and_then(|g| *g);
        let in_menu = crate::services::mmr::MENU_VISIBLE.load(Ordering::Relaxed);
        let in_constructed = crate::ui::constructed_overlay::is_constructed_active();
        let in_bg_game = crate::services::minion_pool::live().in_game;
        let mem = crate::services::hs_memory::view();
        let mem_blocks_bg = mem.ok
            && mem
                .scene
                .is_some_and(|s| s != crate::services::hs_memory::SCENE_GAMEPLAY);
        let disabled = std::env::var("BGT_COUNTERS").is_ok_and(|v| v == "0")
            || crate::ui::user_layout::bg_counters_hidden();
        let Some(game) = game.filter(|_| {
            in_bg_game && !in_menu && !in_constructed && !mem_blocks_bg && !disabled
        }) else {
            self.window.set_visible(false);
            self.placed_for.set(None);
            return;
        };
        let rev = COUNTERS_REV.load(Ordering::Relaxed);
        let key = Some((game.x, game.y, game.width, game.height));
        if rev == self.rev.get() && key == self.placed_for.get() {
            return;
        }
        self.rev.set(rev);
        self.placed_for.set(key);

        let items = counters();
        for b in [&self.buffs, &self.tallies] {
            while let Some(c) = b.first_child() {
                b.remove(&c);
            }
        }
        if items.is_empty() {
            self.window.set_visible(false);
            return;
        }
        for c in &items {
            let (target, lc, vc) = match c.kind {
                CounterKind::Buff => (&self.buffs, "bgt-counter-label", "bgt-counter-value"),
                CounterKind::Tally => (&self.tallies, "bgt-tally-label", "bgt-tally-value"),
            };
            let cell = GtkBox::new(Orientation::Horizontal, 3);
            let l = Label::new(Some(tr(c.label)));
            l.add_css_class(lc);
            let v = Label::new(Some(&c.value));
            v.add_css_class(vc);
            cell.append(&l);
            cell.append(&v);
            target.append(&cell);
        }
        self.buffs.set_visible(self.buffs.first_child().is_some());
        self.tallies.set_visible(self.tallies.first_child().is_some());
        game_anchor::place(&self.window, &game, ANCHOR);
        game_anchor::refit(&self.window);
    }
}
