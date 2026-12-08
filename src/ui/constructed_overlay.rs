//! GTK4 Constructed (Standard / Wild / Twist / Arena) overlay suite.
//!
//! Renders four native overlay windows using the same `OverlayLayer` +
//! `game_anchor` + `UserLayout` infrastructure as the Battlegrounds panels, so
//! it works identically on Fedora GNOME Wayland (via XWayland override-redirect)
//! and KDE/Sway/Hyprland (via `gtk4-layer-shell`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gdk4::gdk_pixbuf;
use gdk4::prelude::GdkCairoContextExt;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, CssProvider, DrawingArea, EventControllerMotion, GestureClick, Label,
    Orientation, Picture, PolicyType, ScrolledWindow, Window,
};

use crate::constructed::ConstructedSnapshot;
use crate::constructed::deck_view::{DeckCardRow, EntryRow, OppHandSlot, PlayedCardRow, ZoneCard};
use crate::constructed::edge_cases::counters::{ConstructedCounter, CounterGroup, CounterKind};
use crate::services::card_art::CardArtService;
use crate::services::mmr::GAME_GEOMETRY;
use crate::services::x11_geometry::WindowGeometry;
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use crate::ui::panels::game_anchor::{self, GameAnchor};

/// Shared flag checked by BG-only polling panels (`CountersPanel`, `SessionPanel`,
/// `MinionTiersPanel`) so they stay hidden during Constructed matches.
static CONSTRUCTED_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Returns `true` when PenguinStone is actively displaying a Constructed match.
#[must_use]
pub fn is_constructed_active() -> bool {
    CONSTRUCTED_ACTIVE.load(Ordering::Relaxed)
}

/// Update the shared Constructed-active flag.
pub fn set_constructed_active(active: bool) {
    CONSTRUCTED_ACTIVE.store(active, Ordering::Relaxed);
}

/// Interactive actions sent from the Constructed GTK4 overlay back to the
/// background `ConstructedTracker`.
#[derive(Debug, Clone)]
pub enum ConstructedUiAction {
    /// Left-clicking a secret candidate toggles manual rule-out.
    ToggleSecret(String),
    /// Programmatic Blizzard deckstring import (`AAECA...`).
    #[allow(dead_code)]
    ImportDeck(String),
    /// Programmatic reference opponent archetype decklist import.
    #[allow(dead_code)]
    ImportArchetype(String),
}

const BAR_ANCHOR: GameAnchor = GameAnchor::TopRight { right: 12.0, y: 10.0 };
const DECK_ANCHOR: GameAnchor = GameAnchor::TopRight { right: 12.0, y: 52.0 };
const OPP_ANCHOR: GameAnchor = GameAnchor::TopLeft { x: 12.0, y: 52.0 };
const COUNTERS_ANCHOR: GameAnchor = GameAnchor::TopLeft { x: 320.0, y: 4.0 };

const PANEL_WIDTH: i32 = 276;
const ART_W: i32 = 84;
const ART_H: i32 = 24;
const POPUP_CARD_W: i32 = 220;
const POPUP_CARD_H: i32 = 310;

/// CSS stylesheet shared by all Constructed overlay panels.
#[must_use]
pub fn constructed_overlay_css() -> &'static str {
    r"
    window.ps-window { background-color: rgba(16, 15, 24, 0.94); }
    .ps-panel {
        padding: 8px 10px;
        background-color: rgba(16, 15, 24, 0.94);
        border: 2px solid #8a6d3b;
        border-radius: 6px;
    }
    .ps-bar {
        padding: 4px 10px;
        background-color: rgba(16, 15, 24, 0.94);
        border: 2px solid #8a6d3b;
        border-radius: 6px;
    }
    .ps-mode-badge {
        font-size: 10pt;
        font-weight: bold;
        color: #ffd978;
        padding: 1px 6px;
        border-radius: 4px;
        background-color: rgba(138, 109, 59, 0.35);
    }
    .ps-bar-btn {
        font-size: 9.5pt;
        font-weight: bold;
        color: #d8d0e6;
        padding: 2px 7px;
        border-radius: 4px;
        background-color: rgba(255, 255, 255, 0.08);
    }
    .ps-bar-btn:hover {
        background-color: rgba(255, 255, 255, 0.22);
    }
    .ps-bar-btn.active {
        color: #ffd978;
        background-color: rgba(224, 180, 76, 0.25);
    }
    .ps-title { font-size: 11pt; font-weight: bold; color: #f4ead5; }
    .ps-subtitle { font-size: 9pt; color: #b5adc4; }
    .ps-section-header {
        font-size: 8.5pt;
        font-weight: bold;
        color: #e0b44c;
        margin-top: 6px;
        margin-bottom: 2px;
    }
    .ps-card-row {
        padding: 1px 6px;
        border-radius: 4px;
        background-color: rgba(34, 31, 48, 0.92);
        border-left: 3px solid #6b7280;
    }
    .ps-card-row:hover {
        background-color: rgba(54, 49, 76, 0.96);
    }
    .ps-card-row.rarity-rare { border-left-color: #3b82f6; }
    .ps-card-row.rarity-epic { border-left-color: #a855f7; }
    .ps-card-row.rarity-legendary { border-left-color: #f59e0b; }
    .ps-card-row.drawn { opacity: 0.42; }
    .ps-card-row.gift { background-color: rgba(48, 38, 64, 0.95); }
    window.ps-card-popup-window { background: transparent; }
    .ps-card-popup { padding: 2px; background: transparent; }
    .ps-mana {
        font-size: 9.5pt;
        font-weight: bold;
        color: #ffffff;
        background-color: #2563eb;
        border-radius: 10px;
        padding: 0px 6px;
        min-width: 14px;
    }
    .ps-card-name { font-size: 9.5pt; color: #f4ead5; }
    .ps-card-origin { font-size: 8pt; color: #9ca3af; }
    .ps-card-count {
        font-size: 9.5pt;
        font-weight: bold;
        color: #ffd978;
        padding-left: 4px;
    }
    .ps-hand-slot {
        font-size: 8.5pt;
        font-weight: bold;
        color: #e5e7eb;
        background-color: rgba(45, 42, 62, 0.95);
        border: 1px solid #524b6b;
        border-radius: 4px;
        padding: 2px 5px;
    }
    .ps-hand-slot.known { border-color: #e0b44c; color: #ffd978; }
    .ps-hand-slot.coin { border-color: #f59e0b; color: #fde68a; }
    .ps-secret-row {
        padding: 2px 6px;
        border-radius: 4px;
        background-color: rgba(56, 32, 64, 0.9);
        border-left: 3px solid #ec4899;
    }
    .ps-secret-row.ruled-out { opacity: 0.35; }
    .ps-counter-pill {
        padding: 2px 8px;
        border-radius: 4px;
        background-color: rgba(34, 31, 48, 0.95);
        font-size: 9.5pt;
        font-weight: bold;
        color: #f4ead5;
    }
    .ps-counter-pill.good { color: #7fdc8a; }
    .ps-counter-pill.bad { color: #ff7b72; }
    .ps-counter-pill.alert { background-color: rgba(185, 28, 28, 0.85); color: #ffffff; }
    .ps-archetype {
        font-size: 9pt;
        font-weight: bold;
        color: #7dd3fc;
    }
    "
}

fn rarity_css_class(rarity: &str) -> Option<&'static str> {
    match rarity {
        "RARE" => Some("rarity-rare"),
        "EPIC" => Some("rarity-epic"),
        "LEGENDARY" => Some("rarity-legendary"),
        _ => None,
    }
}

/// Format concise draw probability text (`1x: 4.2% · 2x: 8.3%`).
#[must_use]
pub fn format_draw_odds(remaining_total: u32) -> String {
    if remaining_total == 0 {
        return "FATIGUE".to_string();
    }
    let one = (1.0 / remaining_total as f64) * 100.0;
    let two = (2.0_f64.min(remaining_total as f64) / remaining_total as f64) * 100.0;
    format!("1x: {one:.1}% · 2x: {two:.1}%")
}

/// Format compact badge label for an opponent hand slot.
#[must_use]
pub fn format_hand_slot_badge(slot: &OppHandSlot) -> String {
    if slot.is_coin {
        return "Coin".to_string();
    }
    if slot.known {
        let short = if slot.label.len() > 12 {
            format!("{}…", &slot.label[..11])
        } else {
            slot.label.clone()
        };
        return short;
    }
    let mut tag = if slot.from_mulligan {
        "M".to_string()
    } else if let Some(t) = slot.turn {
        format!("T{t}")
    } else {
        "?".to_string()
    };
    if !slot.origin.is_empty() {
        tag.push('✦');
    }
    tag
}

/// Which side of the overlay a hovered Constructed card belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PopupSide {
    /// Hovered row is inside the right-side Player Deck panel; show popup to its left.
    LeftOfDeck,
    /// Hovered row is inside the left-side Opponent panel; show popup to its right.
    RightOfOpp,
}

/// Click-through full-card hover preview window for Constructed deck & opponent rows.
struct ConstructedCardPopup {
    window: Window,
    picture: Picture,
    renders: Arc<CardArtService>,
    current: RefCell<String>,
    generation: Cell<u64>,
}

impl ConstructedCardPopup {
    fn new() -> Self {
        let window = Window::builder()
            .title("PenguinStone Card Preview")
            .decorated(false)
            .resizable(false)
            .build();
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("penguinstone-constructed-card-preview");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Right, false);
        window.set_anchor(Edge::Bottom, false);
        window.add_css_class("ps-card-popup-window");

        let frame = GtkBox::new(Orientation::Horizontal, 0);
        frame.add_css_class("ps-card-popup");
        let picture = Picture::new();
        picture.set_size_request(POPUP_CARD_W, POPUP_CARD_H);
        picture.set_can_shrink(true);
        picture.set_content_fit(gtk4::ContentFit::Contain);
        frame.append(&picture);
        window.set_child(Some(&frame));
        crate::ui::layer::set_click_through(&window, true);

        Self {
            window,
            picture,
            renders: Arc::new(CardArtService::constructed_renders()),
            current: RefCell::new(String::new()),
            generation: Cell::new(0),
        }
    }

    fn show(
        self: &Rc<Self>,
        panel_window: &Window,
        row: &gtk4::Widget,
        card_id: &str,
        side: PopupSide,
    ) {
        if card_id.is_empty() || crate::ui::layer::edit_mode() {
            return;
        }
        self.generation.set(self.generation.get() + 1);
        if *self.current.borrow() != card_id {
            *self.current.borrow_mut() = card_id.to_string();
            let cached = self.renders.cache_path(card_id);
            if cached.is_file() {
                self.picture.set_filename(Some(&cached));
            } else {
                self.picture.set_paintable(None::<&gdk4::Paintable>);
                let renders = Arc::clone(&self.renders);
                let weak = Rc::downgrade(self);
                let id = card_id.to_string();
                glib::spawn_future_local(async move {
                    if let Ok(path) = renders.get(&id).await {
                        if let Some(pop) = weak.upgrade() {
                            if *pop.current.borrow() == id {
                                pop.picture.set_filename(Some(&path));
                            }
                        }
                    }
                });
            }
        }

        let Some(game) = GAME_GEOMETRY.lock().ok().and_then(|g| *g) else {
            return;
        };
        if game.width < 200 || game.height < 200 {
            return;
        }
        let scale = crate::ui::layer::ui_scale().max(1) as f64;
        let k = scale * 1080.0 / game.height.max(1) as f64;
        let game_w = game.width as f64 * 1080.0 / game.height.max(1) as f64;
        let panel_w = panel_window.width().max(PANEL_WIDTH) as f64 * k;
        let pop_w = (POPUP_CARD_W as f64 + 8.0) * k;
        let pop_h = (POPUP_CARD_H as f64 + 8.0) * k;

        let (x, base_y, oy) = match side {
            PopupSide::LeftOfDeck => {
                let (ox, oy) = crate::ui::user_layout::offset("penguinstone-constructed-deck");
                let GameAnchor::TopRight { right: base_r, y: base_y } = DECK_ANCHOR else {
                    return;
                };
                let panel_right = base_r - ox;
                let deck_left = game_w - panel_right - panel_w;
                let mut x = deck_left - pop_w - 8.0;
                if x < 0.0 {
                    x = (game_w - panel_right + 8.0).min((game_w - pop_w).max(0.0));
                }
                (x, base_y, oy)
            }
            PopupSide::RightOfOpp => {
                let (ox, oy) = crate::ui::user_layout::offset("penguinstone-constructed-opponent");
                let GameAnchor::TopLeft { x: base_x, y: base_y } = OPP_ANCHOR else {
                    return;
                };
                let opp_left = base_x + ox;
                let x = (opp_left + panel_w + 8.0).min((game_w - pop_w).max(0.0));
                (x, base_y, oy)
            }
        };

        let row_y = row
            .compute_point(panel_window, &gtk4::graphene::Point::new(0.0, 0.0))
            .map(|p| p.y() as f64)
            .unwrap_or(0.0);
        let y = (base_y + oy + row_y * k - pop_h / 3.0).clamp(0.0, (1080.0 - pop_h).max(0.0));

        game_anchor::place(&self.window, &game, GameAnchor::TopLeft { x, y });
        if !self.window.is_visible() {
            game_anchor::refit(&self.window);
        }
    }

    fn hide_soon(self: &Rc<Self>) {
        let g = self.generation.get() + 1;
        self.generation.set(g);
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(120), move || {
            if let Some(pop) = weak.upgrade() {
                if pop.generation.get() == g {
                    pop.window.set_visible(false);
                    pop.current.borrow_mut().clear();
                }
            }
        });
    }

    fn hide(&self) {
        self.generation.set(self.generation.get() + 1);
        self.window.set_visible(false);
        self.current.borrow_mut().clear();
    }
}

/// Manages all Constructed GTK4 overlay windows as a single cohesive unit.
pub struct ConstructedOverlaySuite {
    bar_window: Window,
    bar_mode_label: Label,
    deck_window: Window,
    deck_scroll: ScrolledWindow,
    deck_header_title: Label,
    deck_header_sub: Label,
    deck_list_box: GtkBox,
    opp_window: Window,
    opp_scroll: ScrolledWindow,
    opp_header_title: Label,
    opp_header_arch: Label,
    opp_header_sub: Label,
    opp_hand_box: GtkBox,
    opp_list_box: GtkBox,
    counters_window: Window,
    counters_box: GtkBox,
    card_tiles: Arc<CardArtService>,
    tile_cache: Rc<RefCell<HashMap<String, gdk_pixbuf::Pixbuf>>>,
    card_popup: Rc<ConstructedCardPopup>,

    action_tx: tokio::sync::mpsc::UnboundedSender<ConstructedUiAction>,
    latest_snapshot: RefCell<Option<ConstructedSnapshot>>,
    current_geometry: RefCell<Option<WindowGeometry>>,
    last_placed_geometry: RefCell<Option<WindowGeometry>>,
    last_deck_height: Cell<i32>,
    last_opp_height: Cell<i32>,
    show_deck: Rc<Cell<bool>>,
    show_opp: Rc<Cell<bool>>,
    show_counters: Rc<Cell<bool>>,
    visible: Cell<bool>,
}

impl ConstructedOverlaySuite {
    pub fn new(action_tx: tokio::sync::mpsc::UnboundedSender<ConstructedUiAction>) -> Rc<Self> {
        let show_deck = Rc::new(Cell::new(true));
        let show_opp = Rc::new(Cell::new(true));
        let show_counters = Rc::new(Cell::new(true));

        // 1. Control Bar Window
        let bar_window = build_overlay_window(
            "PenguinStone Constructed Bar",
            "penguinstone-constructed-bar",
            false,
            true,
            false,
        );
        let bar_box = GtkBox::new(Orientation::Horizontal, 6);
        bar_box.add_css_class("ps-bar");
        let bar_mode_label = Label::new(Some("🐧 STD"));
        bar_mode_label.add_css_class("ps-mode-badge");
        bar_box.append(&bar_mode_label);

        let dk_btn = make_toggle_pill("DK", true);
        let op_btn = make_toggle_pill("OP", true);
        let ct_btn = make_toggle_pill("CT", true);
        let lethal_btn =
            make_toggle_pill("🎯", !crate::ui::user_layout::lethal_alert_hidden());
        let drag_btn = make_toggle_pill("⇲", false);
        let reset_btn = make_toggle_pill("↺", false);
        if !crate::ui::layer::using_x11() {
            lethal_btn.set_tooltip_text(Some("Toggle LETHAL! board damage alert"));
            drag_btn.set_tooltip_text(Some("Toggle panel drag / resize layout mode"));
            reset_btn.set_tooltip_text(Some("Reset panel positions"));
        }

        for w in [&dk_btn, &op_btn, &ct_btn, &lethal_btn, &drag_btn, &reset_btn] {
            bar_box.append(w);
        }
        bar_window.set_child(Some(&bar_box));

        // 2. Player Deck Window
        let deck_window = build_overlay_window(
            "PenguinStone Deck",
            "penguinstone-constructed-deck",
            false,
            true,
            false,
        );
        let deck_outer = GtkBox::new(Orientation::Vertical, 4);
        deck_outer.add_css_class("ps-panel");
        deck_outer.set_size_request(PANEL_WIDTH, -1);

        let deck_header_title = Label::new(Some("Your Deck"));
        deck_header_title.add_css_class("ps-title");
        deck_header_title.set_xalign(0.0);
        let deck_header_sub = Label::new(Some("Waiting for match..."));
        deck_header_sub.add_css_class("ps-subtitle");
        deck_header_sub.set_xalign(0.0);
        deck_outer.append(&deck_header_title);
        deck_outer.append(&deck_header_sub);

        let deck_scroll = ScrolledWindow::builder()
            .hscrollbar_policy(PolicyType::Never)
            .vscrollbar_policy(PolicyType::Automatic)
            .min_content_height(160)
            .max_content_height(740)
            .propagate_natural_height(true)
            .build();
        let deck_list_box = GtkBox::new(Orientation::Vertical, 3);
        deck_scroll.set_child(Some(&deck_list_box));
        deck_outer.append(&deck_scroll);
        deck_window.set_child(Some(&deck_outer));

        // 3. Opponent Window
        let opp_window = build_overlay_window(
            "PenguinStone Opponent",
            "penguinstone-constructed-opponent",
            true,
            false,
            false,
        );
        let opp_outer = GtkBox::new(Orientation::Vertical, 4);
        opp_outer.add_css_class("ps-panel");
        opp_outer.set_size_request(PANEL_WIDTH, -1);

        let opp_header_title = Label::new(Some("Opponent"));
        opp_header_title.add_css_class("ps-title");
        opp_header_title.set_xalign(0.0);
        let opp_header_arch = Label::new(None);
        opp_header_arch.add_css_class("ps-archetype");
        opp_header_arch.set_xalign(0.0);
        let opp_header_sub = Label::new(None);
        opp_header_sub.add_css_class("ps-subtitle");
        opp_header_sub.set_xalign(0.0);
        opp_outer.append(&opp_header_title);
        opp_outer.append(&opp_header_arch);
        opp_outer.append(&opp_header_sub);

        let opp_hand_label = Label::new(Some("OPPONENT HAND"));
        opp_hand_label.add_css_class("ps-section-header");
        opp_hand_label.set_xalign(0.0);
        opp_outer.append(&opp_hand_label);

        let opp_hand_box = GtkBox::new(Orientation::Horizontal, 3);
        opp_outer.append(&opp_hand_box);

        let opp_scroll = ScrolledWindow::builder()
            .hscrollbar_policy(PolicyType::Never)
            .vscrollbar_policy(PolicyType::Automatic)
            .min_content_height(90)
            .max_content_height(600)
            .propagate_natural_height(true)
            .build();
        let opp_list_box = GtkBox::new(Orientation::Vertical, 3);
        opp_scroll.set_child(Some(&opp_list_box));
        opp_outer.append(&opp_scroll);
        opp_window.set_child(Some(&opp_outer));

        // 4. Counters Strip Window (click-through)
        let counters_window = build_overlay_window(
            "PenguinStone Constructed Counters",
            "penguinstone-constructed-counters",
            true,
            false,
            true,
        );
        let counters_box = GtkBox::new(Orientation::Horizontal, 8);
        counters_box.add_css_class("ps-bar");
        counters_window.set_child(Some(&counters_box));

        // Load shared CSS once for display
        let css = CssProvider::new();
        css.load_from_string(constructed_overlay_css());
        gtk4::style_context_add_provider_for_display(
            &WidgetExt::display(&bar_window),
            &css,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );

        let card_tiles = Arc::new(CardArtService::tiles());
        let tile_cache = Rc::new(RefCell::new(HashMap::new()));
        let card_popup = Rc::new(ConstructedCardPopup::new());

        let suite = Rc::new(Self {
            bar_window,
            bar_mode_label,
            deck_window,
            deck_scroll,
            deck_header_title,
            deck_header_sub,
            deck_list_box,
            opp_window,
            opp_scroll,
            opp_header_title,
            opp_header_arch,
            opp_header_sub,
            opp_hand_box,
            opp_list_box,
            counters_window,
            counters_box,
            card_tiles,
            tile_cache,
            card_popup,
            action_tx,
            latest_snapshot: RefCell::new(None),
            current_geometry: RefCell::new(None),
            last_placed_geometry: RefCell::new(None),
            last_deck_height: Cell::new(0),
            last_opp_height: Cell::new(0),
            show_deck,
            show_opp,
            show_counters,
            visible: Cell::new(false),
        });

        // Wire interactive control bar clicks
        {
            let weak = Rc::downgrade(&suite);
            let pill = dk_btn.clone();
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                if let Some(s) = weak.upgrade() {
                    let next = !s.show_deck.get();
                    tracing::debug!("Constructed bar clicked: DK -> {}", next);
                    s.show_deck.set(next);
                    if !next {
                        s.card_popup.hide();
                    }
                    set_pill_active(&pill, next);
                    s.sync_visibility(false, false);
                }
            });
            dk_btn.add_controller(click);
        }
        {
            let weak = Rc::downgrade(&suite);
            let pill = op_btn.clone();
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                if let Some(s) = weak.upgrade() {
                    let next = !s.show_opp.get();
                    tracing::debug!("Constructed bar clicked: OP -> {}", next);
                    s.show_opp.set(next);
                    if !next {
                        s.card_popup.hide();
                    }
                    set_pill_active(&pill, next);
                    s.sync_visibility(false, false);
                }
            });
            op_btn.add_controller(click);
        }
        {
            let weak = Rc::downgrade(&suite);
            let pill = ct_btn.clone();
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                if let Some(s) = weak.upgrade() {
                    let next = !s.show_counters.get();
                    tracing::debug!("Constructed bar clicked: CT -> {}", next);
                    s.show_counters.set(next);
                    set_pill_active(&pill, next);
                    s.sync_visibility(false, false);
                }
            });
            ct_btn.add_controller(click);
        }
        {
            let weak = Rc::downgrade(&suite);
            let pill = lethal_btn.clone();
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                let hide = !crate::ui::user_layout::lethal_alert_hidden();
                tracing::debug!("Constructed bar clicked: LETHAL alert -> {}", !hide);
                crate::ui::user_layout::set_lethal_alert_hidden(hide);
                set_pill_active(&pill, !hide);
                if let Some(s) = weak.upgrade() {
                    if let Some(snap) = s.latest_snapshot.borrow().as_ref() {
                        s.rebuild_counters_strip(&snap.counters);
                    }
                    s.sync_visibility(false, false);
                    if s.counters_window.is_visible() {
                        game_anchor::refit(&s.counters_window);
                    }
                }
            });
            lethal_btn.add_controller(click);
        }
        {
            let weak = Rc::downgrade(&suite);
            let pill = drag_btn.clone();
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                let next = !crate::ui::layer::edit_mode();
                tracing::debug!("Constructed bar clicked: Layout mode -> {}", next);
                if next {
                    if let Some(s) = weak.upgrade() {
                        s.card_popup.hide();
                    }
                }
                crate::ui::layer::set_edit_mode(next);
                set_pill_active(&pill, next);
            });
            drag_btn.add_controller(click);
        }
        {
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                tracing::debug!("Constructed bar clicked: Reset positions");
                crate::ui::layer::reset_positions();
            });
            reset_btn.add_controller(click);
        }

        // Keep geometry synced with GAME_GEOMETRY only when Hearthstone actually moves/resizes
        let weak = Rc::downgrade(&suite);
        glib::timeout_add_local(Duration::from_millis(500), move || match weak.upgrade() {
            Some(s) => {
                if s.visible.get() {
                    if let Some(g) = GAME_GEOMETRY.lock().ok().and_then(|g| *g) {
                        if g.width >= 200
                            && g.height >= 200
                            && *s.last_placed_geometry.borrow() != Some(g)
                        {
                            s.place_all(&g, false);
                        }
                    }
                }
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });

        suite
    }

    /// Update tracked Hearthstone window geometry.
    pub fn update_geometry(&self, geom: Option<WindowGeometry>) {
        if let Some(g) = geom {
            if g.width < 200 || g.height < 200 {
                return;
            }
        }
        *self.current_geometry.borrow_mut() = geom;
        if self.visible.get() {
            if let Some(g) = geom {
                if *self.last_placed_geometry.borrow() != Some(g) {
                    self.place_all(&g, false);
                }
            }
        }
    }

    /// Render a fresh [`ConstructedSnapshot`] into all Constructed overlay panels.
    pub fn apply_snapshot(&self, snap: ConstructedSnapshot) {
        let active = snap.active;
        set_constructed_active(active);
        if !active {
            *self.latest_snapshot.borrow_mut() = None;
            self.hide();
            return;
        }

        let badge = snap.mode.short_badge();
        let turn_txt = if snap.turn_round > 0 {
            format!("🐧 {badge} · T{}", snap.turn_round)
        } else {
            format!("🐧 {badge}")
        };
        self.bar_mode_label.set_text(&turn_txt);

        // --- Player Deck Panel ---
        let deck_title = if snap.view.deck_name.is_empty() {
            if snap.player_class_display.is_empty() {
                "Your Deck".to_string()
            } else {
                format!("{} Deck", snap.player_class_display)
            }
        } else {
            snap.view.deck_name.clone()
        };
        self.deck_header_title.set_text(&deck_title);
        self.deck_header_sub.set_text(&format!(
            "Deck: {} · Hand: {} · {}",
            snap.view.remaining_total,
            snap.view.my_hand_count,
            format_draw_odds(snap.view.remaining_total)
        ));

        clear_box(&self.deck_list_box);
        if snap.view.rows.is_empty() {
            let hint = Label::new(Some("Waiting for decklist from game..."));
            hint.add_css_class("ps-subtitle");
            hint.set_wrap(true);
            hint.set_xalign(0.0);
            self.deck_list_box.append(&hint);
        } else {
            for row in &snap.view.rows {
                self.deck_list_box
                    .append(&self.build_deck_row(row, PopupSide::LeftOfDeck));
            }
        }
        self.append_entry_section(
            &self.deck_list_box,
            "TOP OF DECK",
            &snap.view.deck_top,
            PopupSide::LeftOfDeck,
        );
        self.append_entry_section(
            &self.deck_list_box,
            "BOTTOM OF DECK",
            &snap.view.deck_bottom,
            PopupSide::LeftOfDeck,
        );
        if !snap.view.my_atlas.is_empty() {
            append_section_header(&self.deck_list_box, "GODFREY'S ATLAS");
            for card in &snap.view.my_atlas {
                let row = DeckCardRow {
                    dbf_id: 0,
                    name: if card.label.is_empty() {
                        "?".into()
                    } else {
                        card.label.clone()
                    },
                    cost: card.cost,
                    total: 1,
                    remaining: 1,
                    card_id: card.card_id.clone(),
                    rarity: card.rarity.clone(),
                    gift: true,
                    origin: "Atlas (-1)".into(),
                };
                self.deck_list_box
                    .append(&self.build_deck_row(&row, PopupSide::LeftOfDeck));
            }
        }
        if !snap.view.my_effects.is_empty() {
            append_section_header(&self.deck_list_box, "GLOBAL EFFECTS");
            for eff in &snap.view.my_effects {
                let lbl = Label::new(Some(&format!(
                    "✦ {}{}",
                    eff.label,
                    if eff.count > 1 {
                        format!(" ×{}", eff.count)
                    } else {
                        String::new()
                    }
                )));
                lbl.add_css_class("ps-card-name");
                lbl.set_xalign(0.0);
                if !eff.source_name.is_empty() && !crate::ui::layer::using_x11() {
                    lbl.set_tooltip_text(Some(&format!("Source: {}", eff.source_name)));
                }
                self.deck_list_box.append(&lbl);
            }
        }
        self.append_zone_section(
            &self.deck_list_box,
            "1-COST MINIONS (TOL'VIR)",
            &snap.view.my_replay,
            PopupSide::LeftOfDeck,
        );
        for (_cid, pool_label, entries) in &snap.hover_pools {
            append_section_header(&self.deck_list_box, pool_label);
            for e in entries {
                let lbl = Label::new(Some(&format!("({}) {} ×{}", e.cost, e.name, e.count)));
                lbl.add_css_class("ps-subtitle");
                lbl.set_xalign(0.0);
                self.deck_list_box.append(&lbl);
            }
        }

        // --- Opponent Panel ---
        let opp_title = if snap.view.opponent_name.is_empty() {
            "Opponent".to_string()
        } else {
            snap.view.opponent_name.clone()
        };
        self.opp_header_title.set_text(&opp_title);
        if snap.opponent_archetype.is_empty() {
            self.opp_header_arch.set_text(&snap.opponent_class_display);
            self.opp_header_arch
                .set_visible(!snap.opponent_class_display.is_empty());
        } else {
            self.opp_header_arch.set_text(&format!(
                "{} · {}",
                snap.opponent_class_display, snap.opponent_archetype
            ));
            self.opp_header_arch.set_visible(true);
        }
        self.opp_header_sub.set_text(&format!(
            "Deck: {} · Hand: {}",
            snap.view.opp_remaining_total,
            snap.view.opponent_hand_slots.len()
        ));

        clear_box(&self.opp_hand_box);
        for slot in &snap.view.opponent_hand_slots {
            let pill = Label::new(Some(&format_hand_slot_badge(slot)));
            pill.add_css_class("ps-hand-slot");
            if slot.is_coin {
                pill.add_css_class("coin");
            } else if slot.known {
                pill.add_css_class("known");
            }
            if !crate::ui::layer::using_x11() {
                let tip = if slot.known && !slot.origin.is_empty() {
                    format!("{} (← {})", slot.label, slot.origin)
                } else if slot.known {
                    slot.label.clone()
                } else if !slot.origin.is_empty() {
                    format!("Created by {}", slot.origin)
                } else if slot.from_mulligan {
                    "Kept from mulligan".to_string()
                } else if let Some(t) = slot.turn {
                    format!("Drawn on turn {t}")
                } else {
                    "Unknown card".to_string()
                };
                pill.set_tooltip_text(Some(&tip));
            }
            let preview_id = if slot.known && !slot.card_id.is_empty() {
                slot.card_id.as_str()
            } else if !slot.creator_card_id.is_empty() {
                slot.creator_card_id.as_str()
            } else {
                ""
            };
            if !preview_id.is_empty() {
                self.attach_card_hover(&pill, preview_id, PopupSide::RightOfOpp);
            }
            self.opp_hand_box.append(&pill);
        }

        clear_box(&self.opp_list_box);
        if !snap.secrets.is_empty() {
            append_section_header(&self.opp_list_box, "ACTIVE SECRETS (click to cross off)");
            for secret in &snap.secrets {
                let row = GtkBox::new(Orientation::Horizontal, 6);
                row.add_css_class("ps-secret-row");
                if secret.ruled_out {
                    row.add_css_class("ruled-out");
                }
                let cost = Label::new(Some(&secret.cost.to_string()));
                cost.add_css_class("ps-mana");
                cost.set_valign(gtk4::Align::Center);
                let name = Label::new(Some(&secret.name));
                name.add_css_class("ps-card-name");
                name.set_hexpand(true);
                name.set_xalign(0.0);
                name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
                name.set_valign(gtk4::Align::Center);
                row.append(&cost);
                row.append(&name);
                if !secret.card_id.is_empty() {
                    row.append(&self.build_tile_strip(&secret.card_id, true));
                    self.attach_card_hover(&row, &secret.card_id, PopupSide::RightOfOpp);
                }

                let tx = self.action_tx.clone();
                let cid = secret.card_id.clone();
                let click = GestureClick::new();
                click.connect_released(move |_, _, _, _| {
                    let _ = tx.send(ConstructedUiAction::ToggleSecret(cid.clone()));
                });
                row.add_controller(click);
                self.opp_list_box.append(&row);
            }
        }

        if !snap.view.opponent_plays.is_empty() {
            append_section_header(&self.opp_list_box, "PLAYED CARDS");
            for played in &snap.view.opponent_plays {
                self.opp_list_box
                    .append(&self.build_played_row(played, PopupSide::RightOfOpp));
            }
        }
        self.append_zone_section(
            &self.opp_list_box,
            "KNOWN IN OPP DECK",
            &snap.view.opp_deck_known,
            PopupSide::RightOfOpp,
        );
        self.append_zone_section(
            &self.opp_list_box,
            "OPP 1-COST MINIONS",
            &snap.view.opp_replay,
            PopupSide::RightOfOpp,
        );
        if !snap.view.opp_effects.is_empty() {
            append_section_header(&self.opp_list_box, "OPP GLOBAL EFFECTS");
            for eff in &snap.view.opp_effects {
                let lbl = Label::new(Some(&format!("✦ {}", eff.label)));
                lbl.add_css_class("ps-card-name");
                lbl.set_xalign(0.0);
                self.opp_list_box.append(&lbl);
            }
        }

        // --- Counters Strip ---
        self.rebuild_counters_strip(&snap.counters);

        // Dynamically size scroll containers so GTK4 shows the full decklist
        // (up to 740px) instead of collapsing to ~3 rows on refit.
        let deck_items = count_box_children(&self.deck_list_box);
        let deck_h = (deck_items * 30 + 14).clamp(110, 740);
        let deck_height_changed = self.last_deck_height.replace(deck_h) != deck_h;
        if deck_height_changed {
            self.deck_scroll.set_min_content_height(deck_h);
        }

        let opp_items = count_box_children(&self.opp_list_box);
        let opp_h = if opp_items == 0 {
            36
        } else {
            (opp_items * 30 + 14).clamp(80, 600)
        };
        let opp_height_changed = self.last_opp_height.replace(opp_h) != opp_h;
        if opp_height_changed {
            self.opp_scroll.set_min_content_height(opp_h);
        }

        *self.latest_snapshot.borrow_mut() = Some(snap);
        let was_visible = self.visible.replace(true);
        self.sync_visibility(
            !was_visible || deck_height_changed,
            !was_visible || opp_height_changed,
        );
    }

    fn rebuild_counters_strip(&self, counters: &[ConstructedCounter]) {
        let hide_lethal = crate::ui::user_layout::lethal_alert_hidden();
        clear_box(&self.counters_box);
        for c in counters {
            if hide_lethal && c.icon == "🎯" {
                continue;
            }
            let text = match c.group {
                CounterGroup::Attack => format!("{} {}", c.icon, c.text),
                CounterGroup::Panel => format!("{} {}", c.icon, c.text),
            };
            let pill = Label::new(Some(&text));
            pill.add_css_class("ps-counter-pill");
            match c.kind {
                CounterKind::Good => pill.add_css_class("good"),
                CounterKind::Bad => pill.add_css_class("bad"),
                CounterKind::Neutral => {}
            }
            if c.alert {
                pill.add_css_class("alert");
            }
            self.counters_box.append(&pill);
        }
    }

    /// Hide all Constructed overlay windows immediately.
    pub fn hide(&self) {
        self.visible.set(false);
        *self.last_placed_geometry.borrow_mut() = None;
        self.last_deck_height.set(0);
        self.last_opp_height.set(0);
        set_constructed_active(false);
        self.card_popup.hide();
        self.bar_window.set_visible(false);
        self.deck_window.set_visible(false);
        self.opp_window.set_visible(false);
        self.counters_window.set_visible(false);
    }

    fn sync_visibility(&self, refit_deck: bool, refit_opp: bool) {
        if !self.visible.get() {
            return;
        }
        let geom = (*self.current_geometry.borrow())
            .or_else(|| GAME_GEOMETRY.lock().ok().and_then(|g| *g))
            .filter(|g| g.width >= 200 && g.height >= 200);

        if !self.bar_window.is_visible() {
            self.bar_window.set_visible(true);
        }
        let want_deck = self.show_deck.get();
        if self.deck_window.is_visible() != want_deck {
            self.deck_window.set_visible(want_deck);
        }
        let want_opp = self.show_opp.get();
        if self.opp_window.is_visible() != want_opp {
            self.opp_window.set_visible(want_opp);
        }
        let has_counters = self.counters_box.first_child().is_some();
        let want_counters = self.show_counters.get() && has_counters;
        if self.counters_window.is_visible() != want_counters {
            self.counters_window.set_visible(want_counters);
        }

        if let Some(g) = geom {
            self.place_all(&g, false);
            // Only refit deck/opponent windows when their list height actually changed;
            // never unmap/remap bar_window during gameplay so clicks are never dropped.
            if refit_deck && self.deck_window.is_visible() {
                game_anchor::refit(&self.deck_window);
            }
            if refit_opp && self.opp_window.is_visible() {
                game_anchor::refit(&self.opp_window);
            }
        }
    }

    fn place_all(&self, game: &WindowGeometry, do_refit: bool) {
        *self.last_placed_geometry.borrow_mut() = Some(*game);
        if self.bar_window.is_visible() {
            game_anchor::place(&self.bar_window, game, BAR_ANCHOR);
            if do_refit {
                game_anchor::refit(&self.bar_window);
            }
        }
        if self.deck_window.is_visible() {
            game_anchor::place(&self.deck_window, game, DECK_ANCHOR);
            if do_refit {
                game_anchor::refit(&self.deck_window);
            }
        }
        if self.opp_window.is_visible() {
            game_anchor::place(&self.opp_window, game, OPP_ANCHOR);
            if do_refit {
                game_anchor::refit(&self.opp_window);
            }
        }
        if self.counters_window.is_visible() {
            game_anchor::place(&self.counters_window, game, COUNTERS_ANCHOR);
            if do_refit {
                game_anchor::refit(&self.counters_window);
            }
        }
    }

    /// Draws a HearthstoneJSON row tile cropped past the left cost box and
    /// faded smoothly into the card row background on the left.
    fn build_tile_strip(&self, card_id: &str, gift: bool) -> DrawingArea {
        let area = DrawingArea::new();
        area.set_content_width(ART_W);
        area.set_content_height(ART_H);
        area.set_valign(gtk4::Align::Center);

        let cached = self.tile_cache.borrow().get(card_id).cloned();
        let pix: Rc<RefCell<Option<gdk_pixbuf::Pixbuf>>> = Rc::new(RefCell::new(cached));
        let (bg_r, bg_g, bg_b) = if gift {
            (48.0 / 255.0, 38.0 / 255.0, 64.0 / 255.0)
        } else {
            (34.0 / 255.0, 31.0 / 255.0, 48.0 / 255.0)
        };
        {
            let pix = Rc::clone(&pix);
            area.set_draw_func(move |_, cr, w, h| {
                let Some(p) = pix.borrow().clone() else {
                    return;
                };
                // HearthstoneJSON tiles reserve the left ~35% for a mana badge;
                // crop past it so the artwork fills the right side of the row.
                let skip = (p.width() as f64 * 0.35).round();
                let (pw, ph) = ((p.width() as f64 - skip).max(1.0), p.height().max(1) as f64);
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

                let grad = gtk4::cairo::LinearGradient::new(0.0, 0.0, w as f64 * 0.50, 0.0);
                grad.add_color_stop_rgba(0.0, bg_r, bg_g, bg_b, 1.0);
                grad.add_color_stop_rgba(1.0, bg_r, bg_g, bg_b, 0.0);
                cr.set_source(&grad).ok();
                cr.rectangle(0.0, 0.0, w as f64, h as f64);
                cr.fill().ok();
            });
        }

        if pix.borrow().is_none() && !card_id.is_empty() {
            let tiles = Arc::clone(&self.card_tiles);
            let cache = Rc::clone(&self.tile_cache);
            let id = card_id.to_string();
            let weak = area.downgrade();
            glib::spawn_future_local(async move {
                if let Ok(path) = tiles.get(&id).await {
                    if let Ok(p) = gdk_pixbuf::Pixbuf::from_file(&path) {
                        cache.borrow_mut().insert(id, p.clone());
                        *pix.borrow_mut() = Some(p);
                        if let Some(a) = weak.upgrade() {
                            a.queue_draw();
                        }
                    }
                }
            });
        }

        area
    }

    fn attach_card_hover(
        &self,
        widget: &impl IsA<gtk4::Widget>,
        card_id: &str,
        side: PopupSide,
    ) {
        if card_id.is_empty() {
            return;
        }
        let panel_window = match side {
            PopupSide::LeftOfDeck => self.deck_window.clone(),
            PopupSide::RightOfOpp => self.opp_window.clone(),
        };
        let motion = EventControllerMotion::new();
        {
            let popup = Rc::clone(&self.card_popup);
            let id = card_id.to_string();
            let w: gtk4::Widget = widget.upcast_ref().clone();
            motion.connect_enter(move |_, _, _| {
                popup.show(&panel_window, &w, &id, side);
            });
        }
        {
            let popup = Rc::clone(&self.card_popup);
            motion.connect_leave(move |_| {
                popup.hide_soon();
            });
        }
        widget.add_controller(motion);
    }

    fn build_deck_row(&self, row: &DeckCardRow, side: PopupSide) -> GtkBox {
        let h = GtkBox::new(Orientation::Horizontal, 6);
        h.add_css_class("ps-card-row");
        if let Some(rc) = rarity_css_class(&row.rarity) {
            h.add_css_class(rc);
        }
        if row.remaining == 0 {
            h.add_css_class("drawn");
        }
        if row.gift {
            h.add_css_class("gift");
        }

        let mana_text = if row.cost < 0 {
            "?".to_string()
        } else {
            row.cost.to_string()
        };
        let mana = Label::new(Some(&mana_text));
        mana.add_css_class("ps-mana");
        mana.set_valign(gtk4::Align::Center);
        h.append(&mana);

        let text_col = GtkBox::new(Orientation::Vertical, 0);
        text_col.set_hexpand(true);
        text_col.set_valign(gtk4::Align::Center);
        let name_str = if row.gift {
            format!("🎁 {}", row.name)
        } else {
            row.name.clone()
        };
        let name = Label::new(Some(&name_str));
        name.add_css_class("ps-card-name");
        name.set_xalign(0.0);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        text_col.append(&name);

        if !row.origin.is_empty() {
            let orig = Label::new(Some(&format!("← {}", row.origin)));
            orig.add_css_class("ps-card-origin");
            orig.set_xalign(0.0);
            orig.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            text_col.append(&orig);
        }
        h.append(&text_col);

        if !row.card_id.is_empty() {
            h.append(&self.build_tile_strip(&row.card_id, row.gift));
            self.attach_card_hover(&h, &row.card_id, side);
        }

        let count_str = if row.rarity == "LEGENDARY" && row.remaining == 1 && !row.gift {
            "★".to_string()
        } else if row.remaining > 1 || (row.gift && row.remaining >= 1) {
            format!("×{}", row.remaining)
        } else if row.remaining == 0 {
            "0".to_string()
        } else {
            String::new()
        };
        if !count_str.is_empty() {
            let cnt = Label::new(Some(&count_str));
            cnt.add_css_class("ps-card-count");
            cnt.set_valign(gtk4::Align::Center);
            h.append(&cnt);
        }

        h
    }

    fn build_played_row(&self, row: &PlayedCardRow, side: PopupSide) -> GtkBox {
        let h = GtkBox::new(Orientation::Horizontal, 6);
        h.add_css_class("ps-card-row");
        if let Some(rc) = rarity_css_class(&row.rarity) {
            h.add_css_class(rc);
        }
        if row.created {
            h.add_css_class("gift");
        }

        let mana = Label::new(Some(&row.cost.to_string()));
        mana.add_css_class("ps-mana");
        mana.set_valign(gtk4::Align::Center);
        h.append(&mana);

        let text_col = GtkBox::new(Orientation::Vertical, 0);
        text_col.set_hexpand(true);
        text_col.set_valign(gtk4::Align::Center);
        let name = Label::new(Some(&row.label));
        name.add_css_class("ps-card-name");
        name.set_xalign(0.0);
        name.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        text_col.append(&name);
        if !row.origin.is_empty() {
            let orig = Label::new(Some(&format!("← {}", row.origin)));
            orig.add_css_class("ps-card-origin");
            orig.set_xalign(0.0);
            orig.set_ellipsize(gtk4::pango::EllipsizeMode::End);
            text_col.append(&orig);
        }
        h.append(&text_col);

        if !row.card_id.is_empty() {
            h.append(&self.build_tile_strip(&row.card_id, row.created));
            self.attach_card_hover(&h, &row.card_id, side);
        }

        if row.count > 1 {
            let cnt = Label::new(Some(&format!("×{}", row.count)));
            cnt.add_css_class("ps-card-count");
            cnt.set_valign(gtk4::Align::Center);
            h.append(&cnt);
        }
        h
    }

    fn append_entry_section(
        &self,
        parent: &GtkBox,
        title: &str,
        entries: &[EntryRow],
        side: PopupSide,
    ) {
        if entries.is_empty() {
            return;
        }
        append_section_header(parent, title);
        for e in entries {
            let row = DeckCardRow {
                dbf_id: 0,
                name: e.label.clone(),
                cost: -1,
                total: e.count,
                remaining: e.count,
                card_id: e.card_id.clone(),
                rarity: e.rarity.clone(),
                gift: true,
                origin: e.origin.clone(),
            };
            parent.append(&self.build_deck_row(&row, side));
        }
    }

    fn append_zone_section(
        &self,
        parent: &GtkBox,
        title: &str,
        cards: &[ZoneCard],
        side: PopupSide,
    ) {
        if cards.is_empty() {
            return;
        }
        append_section_header(parent, title);
        for c in cards {
            let row = DeckCardRow {
                dbf_id: 0,
                name: c.label.clone(),
                cost: c.cost,
                total: c.count,
                remaining: if c.struck { 0 } else { c.count },
                card_id: c.card_id.clone(),
                rarity: c.rarity.clone(),
                gift: !c.origin.is_empty(),
                origin: c.origin.clone(),
            };
            parent.append(&self.build_deck_row(&row, side));
        }
    }
}

fn build_overlay_window(
    title: &str,
    namespace: &str,
    anchor_left: bool,
    anchor_right: bool,
    click_through: bool,
) -> Window {
    let window = Window::builder()
        .title(title)
        .decorated(false)
        .resizable(false)
        .build();
    window.init_layer_shell();
    window.set_layer(Layer::Overlay);
    window.set_namespace(namespace);
    window.set_exclusive_zone(-1);
    window.set_keyboard_mode(KeyboardMode::None);
    window.set_anchor(Edge::Top, true);
    window.set_anchor(Edge::Left, anchor_left);
    window.set_anchor(Edge::Right, anchor_right);
    window.set_anchor(Edge::Bottom, false);
    window.add_css_class("ps-window");
    if click_through {
        crate::ui::layer::set_click_through(&window, true);
    }
    window
}

fn make_toggle_pill(text: &str, active: bool) -> Label {
    let l = Label::new(Some(text));
    l.add_css_class("ps-bar-btn");
    if active {
        l.add_css_class("active");
    }
    l
}

fn set_pill_active(label: &Label, active: bool) {
    if active {
        label.add_css_class("active");
    } else {
        label.remove_css_class("active");
    }
}

fn clear_box(b: &GtkBox) {
    while let Some(child) = b.first_child() {
        b.remove(&child);
    }
}

fn count_box_children(b: &GtkBox) -> i32 {
    let mut n = 0;
    let mut child = b.first_child();
    while let Some(w) = child {
        n += 1;
        child = w.next_sibling();
    }
    n
}

fn append_section_header(parent: &GtkBox, title: &str) {
    let hdr = Label::new(Some(title));
    hdr.add_css_class("ps-section-header");
    hdr.set_xalign(0.0);
    parent.append(&hdr);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_draw_odds_and_hand_badges() {
        assert_eq!(format_draw_odds(0), "FATIGUE");
        assert_eq!(format_draw_odds(20), "1x: 5.0% · 2x: 10.0%");

        let coin = OppHandSlot {
            label: "The Coin".into(),
            known: true,
            origin: String::new(),
            creator_card_id: String::new(),
            cost: 0,
            card_id: String::new(),
            rarity: String::new(),
            turn: Some(1),
            from_mulligan: true,
            is_coin: true,
            pos: 5,
        };
        assert_eq!(format_hand_slot_badge(&coin), "Coin");

        let created = OppHandSlot {
            label: "?".into(),
            known: false,
            origin: "Azalina".into(),
            creator_card_id: "JAIL_430".into(),
            cost: -1,
            card_id: String::new(),
            rarity: String::new(),
            turn: Some(4),
            from_mulligan: false,
            is_coin: false,
            pos: 2,
        };
        assert_eq!(format_hand_slot_badge(&created), "T4✦");
    }

    #[test]
    fn css_contains_constructed_classes() {
        let css = constructed_overlay_css();
        assert!(css.contains(".ps-card-row"));
        assert!(css.contains(".ps-secret-row"));
        assert!(css.contains(".ps-counter-pill"));
    }
}
