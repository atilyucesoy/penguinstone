//! GTK4 Constructed (Standard / Wild / Twist / Arena) overlay suite.
//!
//! Renders four native overlay windows using the same `OverlayLayer` +
//! `game_anchor` + `UserLayout` infrastructure as the Battlegrounds panels, so
//! it works identically on Fedora GNOME Wayland (via XWayland override-redirect)
//! and KDE/Sway/Hyprland (via `gtk4-layer-shell`).

use crate::i18n::{tr, tr_deck, tr_shared, trf};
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
use crate::ui::user_layout;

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
    /// Compare active deck against an HSGuru URL or deckstring from the clipboard.
    #[allow(dead_code)]
    CompareHsGuru(String),
    /// Clear the current HSGuru comparison diff.
    #[allow(dead_code)]
    ClearHsGuruDiff,
    /// Toggle HSMonk mulligan display between opponent-class matchup and All Classes.
    ToggleMulliganMatchupMode,
    /// Cycle through ranked HSMonk archetype candidates (`-1` or `+1`).
    CycleMulliganArchetype(i32),
    /// Force-refresh HSMonk mulligan stats for the active deck.
    RefreshMulliganStats,
}

const BAR_ANCHOR: GameAnchor = GameAnchor::TopRight { right: 12.0, y: 10.0 };
const DECK_ANCHOR: GameAnchor = GameAnchor::TopRight { right: 12.0, y: 52.0 };
const OPP_ANCHOR: GameAnchor = GameAnchor::TopLeft { x: 12.0, y: 52.0 };
const COUNTERS_ANCHOR: GameAnchor = GameAnchor::TopLeft { x: 350.0, y: 4.0 };

const PANEL_WIDTH: i32 = 316;
const ART_W: i32 = 96;
const ART_H: i32 = 28;
const HERO_PORTRAIT_PX: i32 = 38;
const POPUP_CARD_W: i32 = 230;
const POPUP_CARD_H: i32 = 324;

/// CSS stylesheet shared by all Constructed overlay panels.
#[must_use]
pub fn constructed_overlay_css() -> &'static str {
    r#"
    window.ps-window { background-color: transparent; }
    .ps-panel {
        padding: 9px 10px;
        background-color: rgba(22, 18, 14, 0.94);
        border: 1px solid rgba(148, 122, 82, 0.56);
        border-radius: 9px;
    }
    .ps-bar {
        padding: 4px 10px;
        background-color: rgba(22, 18, 14, 0.94);
        border: 1px solid rgba(148, 122, 82, 0.56);
        border-radius: 9px;
    }
    .ps-mode-badge {
        font-size: 9.5pt;
        font-weight: bold;
        color: #e5bc5b;
        padding: 2px 7px;
        border-radius: 5px;
        background-color: rgba(148, 122, 82, 0.18);
        border: 1px solid rgba(148, 122, 82, 0.34);
        transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
    }
    .ps-mode-badge:hover {
        background-color: rgba(181, 134, 48, 0.36);
        border-color: #e5bc5b;
        color: #fff6e6;
    }
    .ps-bar-btn {
        font-size: 9pt;
        font-weight: bold;
        color: #cfc3af;
        padding: 2px 7px;
        border-radius: 5px;
        background-color: rgba(42, 35, 27, 0.88);
        border: 1px solid rgba(148, 122, 82, 0.32);
        transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
    }
    .ps-bar-btn:hover {
        background-color: rgba(62, 52, 39, 0.95);
        border-color: rgba(229, 188, 91, 0.62);
        color: #f2eadc;
    }
    .ps-bar-btn.active {
        color: #f8de96;
        background-color: rgba(154, 114, 44, 0.44);
        border-color: #e5bc5b;
    }
    .ps-title { font-size: 11pt; font-weight: bold; color: #f2eadc; }
    .ps-subtitle { font-size: 8.8pt; color: #aca08c; }
    .ps-hero-portrait {
        border: 1px solid rgba(148, 122, 82, 0.60);
        border-radius: 6px;
        background-color: #17130f;
    }
    .ps-section-header {
        font-size: 8.2pt;
        font-weight: bold;
        color: #e5bc5b;
        letter-spacing: 0.4px;
        margin-top: 6px;
        margin-bottom: 2px;
    }
    .ps-card-row {
        padding: 1px 6px;
        border-radius: 5px;
        background-color: rgba(38, 32, 25, 0.92);
        border: 1px solid rgba(148, 122, 82, 0.22);
        transition: background-color 120ms ease, border-color 120ms ease;
    }
    .ps-card-row:hover {
        background-color: rgba(56, 47, 36, 0.96);
        border-color: rgba(229, 188, 91, 0.48);
    }
    .ps-card-row.rarity-rare { border-color: rgba(104, 166, 218, 0.52); }
    .ps-card-row.rarity-epic { border-color: rgba(182, 132, 214, 0.52); }
    .ps-card-row.rarity-legendary { border-color: rgba(229, 188, 91, 0.65); }
    .ps-card-row.drawn {
        opacity: 0.36;
    }
    .ps-card-row.drawn .ps-card-name {
        color: #aca08c;
    }
    .ps-card-row.gift {
        background-color: rgba(44, 50, 36, 0.94);
        border-color: rgba(123, 196, 127, 0.38);
    }
    window.ps-card-popup-window { background: transparent; }
    .ps-card-popup { padding: 2px; background: transparent; }
    .ps-mana {
        font-size: 9pt;
        font-weight: bold;
        color: #ffffff;
        background-color: #366ca3;
        border: 1px solid rgba(154, 198, 240, 0.45);
        border-radius: 99px;
        padding: 1px 6px;
        min-width: 16px;
        font-feature-settings: "tnum" 1;
    }
    .ps-card-name { font-size: 9.8pt; color: #f2eadc; }
    .ps-card-origin { font-size: 8pt; color: #aca08c; }
    .ps-card-count {
        font-size: 9.5pt;
        font-weight: bold;
        color: #e5bc5b;
        padding-left: 4px;
        font-feature-settings: "tnum" 1;
    }
    window.ps-hand-window { background: transparent; }
    .ps-hand-slot {
        font-size: 8.5pt;
        font-weight: bold;
        color: #f2eadc;
        background-color: rgba(22, 18, 14, 0.94);
        border: 1px solid rgba(148, 122, 82, 0.56);
        border-radius: 6px;
        padding: 2px 6px;
    }
    .ps-hand-slot.known { border-color: #e5bc5b; color: #f8de96; }
    .ps-hand-slot.coin { border-color: #e5bc5b; color: #fde68a; background-color: rgba(54, 41, 18, 0.94); }
    .ps-hand-slot.created { border-color: rgba(123, 196, 127, 0.72); color: #c5ecc6; background-color: rgba(26, 44, 28, 0.94); }
    .ps-secret-row {
        padding: 2px 7px;
        border-radius: 5px;
        background-color: rgba(52, 34, 42, 0.92);
        border: 1px solid rgba(212, 122, 153, 0.54);
        transition: background-color 120ms ease, opacity 120ms ease;
    }
    .ps-secret-row:hover {
        background-color: rgba(68, 44, 54, 0.96);
    }
    .ps-secret-row.ruled-out { opacity: 0.35; }
    .ps-counter-pill {
        padding: 2px 8px;
        border-radius: 5px;
        background-color: rgba(38, 32, 25, 0.95);
        border: 1px solid rgba(148, 122, 82, 0.28);
        font-size: 8.8pt;
        font-weight: bold;
        color: #f2eadc;
        font-feature-settings: "tnum" 1;
    }
    .ps-counter-pill.good { color: #7bc47f; border-color: rgba(123, 196, 127, 0.42); }
    .ps-counter-pill.bad { color: #e07668; border-color: rgba(224, 118, 104, 0.42); }
    .ps-counter-pill.alert {
        background-color: rgba(168, 54, 46, 0.92);
        border-color: #e07668;
        color: #ffffff;
    }
    .ps-archetype {
        font-size: 8.8pt;
        font-weight: bold;
        color: #8cc990;
    }
    .ps-deck-stats {
        font-size: 8.5pt;
        font-weight: bold;
        color: #7bc47f;
        font-feature-settings: "tnum" 1;
    }
    .ps-stat-row {
        padding: 3px 7px;
        border-radius: 5px;
        background-color: rgba(38, 32, 25, 0.90);
        border: 1px solid rgba(148, 122, 82, 0.22);
        font-size: 8.8pt;
        color: #f2eadc;
    }
    .ps-diff-add { border-color: rgba(123, 196, 127, 0.62); }
    .ps-diff-rem { border-color: rgba(224, 118, 104, 0.62); }
    .ps-res-win { color: #7bc47f; font-weight: bold; }
    .ps-res-loss { color: #e07668; font-weight: bold; }
    .ps-res-tie { color: #e5bc5b; font-weight: bold; }
    .ps-panel scrollbar { background-color: transparent; border: none; }
    .ps-panel scrollbar trough { background-color: transparent; min-width: 6px; min-height: 6px; }
    .ps-panel scrollbar slider {
        background-color: rgba(168, 145, 110, 0.36);
        border-radius: 99px;
        min-width: 5px;
        min-height: 24px;
        border: none;
    }
    .ps-panel scrollbar slider:hover { background-color: rgba(229, 188, 91, 0.72); }
    window.ps-mulligan-card-window { background-color: transparent; }
    .ps-mulligan-card {
        padding: 7px 9px;
        border-radius: 9px;
        background-color: rgba(22, 18, 14, 0.94);
        border: 1px solid rgba(148, 122, 82, 0.56);
    }
    .ps-mulligan-card.keep { border-color: rgba(123, 196, 127, 0.72); }
    .ps-mulligan-card.depends { border-color: rgba(229, 188, 91, 0.72); }
    .ps-mulligan-card.toss { border-color: rgba(224, 118, 104, 0.72); }
    .ps-mulligan-verdict {
        padding: 1px 6px;
        border-radius: 4px;
        font-size: 8.2pt;
        font-weight: bold;
        color: #f2eadc;
        background-color: rgba(94, 84, 70, 0.65);
    }
    .ps-mulligan-verdict.keep { background-color: rgba(54, 118, 60, 0.92); color: #e6fae7; }
    .ps-mulligan-verdict.depends { background-color: rgba(154, 108, 34, 0.92); color: #fef3c7; }
    .ps-mulligan-verdict.toss { background-color: rgba(168, 56, 48, 0.92); color: #fee2e2; }
    .ps-mulligan-wr {
        font-size: 12pt;
        font-weight: bold;
        color: #f2eadc;
        font-feature-settings: "tnum" 1;
    }
    .ps-mulligan-wr.keep { color: #7bc47f; }
    .ps-mulligan-wr.depends { color: #e5bc5b; }
    .ps-mulligan-wr.toss { color: #e07668; }
    .ps-mulligan-impact {
        font-size: 8.8pt;
        font-weight: bold;
        color: #cfc3af;
        font-feature-settings: "tnum" 1;
    }
    .ps-mulligan-impact.pos { color: #7bc47f; }
    .ps-mulligan-impact.neg { color: #e07668; }
    .ps-mulligan-kept {
        font-size: 8.8pt;
        color: #cfc3af;
        font-feature-settings: "tnum" 1;
    }
    .ps-mulligan-meta {
        font-size: 8pt;
        color: #aca08c;
    }
    .ps-mulligan-bar {
        padding: 4px 10px;
        border-radius: 9px;
        background-color: rgba(22, 18, 14, 0.94);
        border: 1px solid rgba(148, 122, 82, 0.56);
    }
    .ps-mulligan-bar-title {
        font-size: 9.2pt;
        font-weight: bold;
        color: #e5bc5b;
    }
    "#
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
        return tr("FATIGUE").to_string();
    }
    let one = (1.0 / remaining_total as f64) * 100.0;
    let two = (2.0_f64.min(remaining_total as f64) / remaining_total as f64) * 100.0;
    format!("1x: {one:.1}% · 2x: {two:.1}%")
}

fn truncate_badge_label(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let clipped: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{clipped}…")
    }
}

/// Format an on-board badge ONLY for special opponent hand cards (Coin,
/// revealed/known cards, or generated/created cards). Normal drawn/mulligan
/// cards return `None` so `T1`/`T2`/`M` clutter never appears on the board.
#[must_use]
pub fn format_special_hand_badge(slot: &OppHandSlot) -> Option<(&'static str, String)> {
    if slot.is_coin {
        return Some(("coin", tr("Coin").to_string()));
    }
    if slot.known && !slot.label.is_empty() && slot.label != "?" {
        return Some(("known", truncate_badge_label(&slot.label, 12)));
    }
    if !slot.origin.is_empty() {
        return Some(("created", format!("✦ {}", truncate_badge_label(&slot.origin, 11))));
    }
    None
}

/// Format compact badge label for an opponent hand slot.
#[must_use]
pub fn format_hand_slot_badge(slot: &OppHandSlot) -> String {
    if slot.is_coin {
        return tr("Coin").to_string();
    }
    if slot.known {
        return truncate_badge_label(&slot.label, 12);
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

/// One click-through mulligan stat badge floated above an offered opening card.
struct MulliganCardSlotWidgets {
    win: Window,
    card_box: GtkBox,
    verdict_lbl: Label,
    wr_lbl: Label,
    impact_lbl: Label,
    kept_lbl: Label,
    meta_lbl: Label,
}

/// Compact clickable header bar shown during mulligan with matchup & archetype controls.
struct MulliganHeaderWidgets {
    win: Window,
    title_lbl: Label,
    prev_btn: Label,
    next_btn: Label,
    mode_btn: Label,
}

/// Manages all Constructed GTK4 overlay windows as a single cohesive unit.
pub struct ConstructedOverlaySuite {
    bar_window: Window,
    bar_mode_label: Label,
    deck_window: Window,
    deck_scroll: ScrolledWindow,
    deck_hero_pic: Picture,
    deck_hero_id: RefCell<String>,
    deck_header_title: Label,
    deck_header_sub: Label,
    deck_header_stats: Label,
    deck_list_box: GtkBox,
    opp_window: Window,
    opp_scroll: ScrolledWindow,
    opp_hero_pic: Picture,
    opp_hero_id: RefCell<String>,
    opp_header_title: Label,
    opp_header_arch: Label,
    opp_header_sub: Label,
    opp_list_box: GtkBox,
    /// Click-through special-card badges positioned directly over the opponent's
    /// card fan at the top-center of the board (Coin, revealed, generated).
    opp_hand_windows: Vec<(Window, Label)>,
    /// Click-through HSMonk mulligan stat badges floated directly above each offered card.
    mulligan_card_windows: Vec<MulliganCardSlotWidgets>,
    /// Compact clickable header bar with matchup toggle & archetype switcher during mulligan.
    mulligan_header: MulliganHeaderWidgets,
    counters_window: Window,
    counters_box: GtkBox,
    card_tiles: Arc<CardArtService>,
    hero_art: Arc<CardArtService>,
    tile_cache: Rc<RefCell<HashMap<String, gdk_pixbuf::Pixbuf>>>,
    card_popup: Rc<ConstructedCardPopup>,

    action_tx: tokio::sync::mpsc::UnboundedSender<ConstructedUiAction>,
    latest_snapshot: RefCell<Option<ConstructedSnapshot>>,
    current_geometry: RefCell<Option<WindowGeometry>>,
    last_placed_geometry: RefCell<Option<WindowGeometry>>,
    last_deck_height: Cell<i32>,
    last_opp_height: Cell<i32>,
    last_layout_rev: Cell<u64>,
    is_preview: Cell<bool>,
    visible: Cell<bool>,
}

impl ConstructedOverlaySuite {
    pub fn new(action_tx: tokio::sync::mpsc::UnboundedSender<ConstructedUiAction>) -> Rc<Self> {
        // 1. Control Bar Window (clean Penguin + Turn pill; panels drag freely)
        let bar_window = build_overlay_window(
            "PenguinStone Constructed Bar",
            "penguinstone-constructed-bar",
            false,
            true,
            false,
        );
        let bar_box = GtkBox::new(Orientation::Horizontal, 6);
        bar_box.add_css_class("ps-bar");
        let bar_mode_label = Label::new(Some("🐧"));
        bar_mode_label.add_css_class("ps-mode-badge");
        {
            let click = GestureClick::new();
            click.connect_released(|_, _, _, _| {
                crate::ui::hub::request_open_hub();
            });
            bar_mode_label.add_controller(click);
        }
        bar_box.append(&bar_mode_label);
        bar_window.set_child(Some(&bar_box));

        // 2. Player Deck Window (hero portrait + minimize-to-plus + corner resize)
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

        let (deck_root, deck_min_btn) =
            crate::ui::zoom::wrap_collapsible(&deck_window, &deck_outer);

        let deck_hdr_row = GtkBox::new(Orientation::Horizontal, 8);
        let deck_hero_pic = Picture::new();
        deck_hero_pic.set_size_request(HERO_PORTRAIT_PX, HERO_PORTRAIT_PX);
        deck_hero_pic.set_can_shrink(true);
        deck_hero_pic.set_content_fit(gtk4::ContentFit::Cover);
        deck_hero_pic.add_css_class("ps-hero-portrait");
        deck_hero_pic.set_valign(gtk4::Align::Center);
        deck_hero_pic.set_visible(false);

        let deck_hdr_col = GtkBox::new(Orientation::Vertical, 1);
        deck_hdr_col.set_hexpand(true);
        let deck_header_title = Label::new(Some(tr("Your Deck")));
        deck_header_title.add_css_class("ps-title");
        deck_header_title.set_xalign(0.0);
        deck_header_title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        let deck_header_sub = Label::new(Some(tr("Waiting for match...")));
        deck_header_sub.add_css_class("ps-subtitle");
        deck_header_sub.set_xalign(0.0);
        let deck_header_stats = Label::new(None);
        deck_header_stats.add_css_class("ps-deck-stats");
        deck_header_stats.set_xalign(0.0);
        deck_header_stats.set_visible(false);
        deck_hdr_col.append(&deck_header_title);
        deck_hdr_col.append(&deck_header_sub);
        deck_hdr_col.append(&deck_header_stats);

        deck_min_btn.set_valign(gtk4::Align::Start);
        deck_hdr_row.append(&deck_hero_pic);
        deck_hdr_row.append(&deck_hdr_col);
        deck_hdr_row.append(&deck_min_btn);
        deck_outer.append(&deck_hdr_row);

        let deck_scroll = ScrolledWindow::builder()
            .hscrollbar_policy(PolicyType::Never)
            .vscrollbar_policy(PolicyType::Automatic)
            .min_content_height(160)
            .max_content_height(760)
            .propagate_natural_height(true)
            .build();
        let deck_list_box = GtkBox::new(Orientation::Vertical, 3);
        deck_scroll.set_child(Some(&deck_list_box));
        deck_outer.append(&deck_scroll);
        deck_window.set_child(Some(&deck_root));

        // 3. Opponent Window (hero portrait + played cards, secrets + minimize-to-plus)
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

        let (opp_root, opp_min_btn) =
            crate::ui::zoom::wrap_collapsible(&opp_window, &opp_outer);

        let opp_hdr_row = GtkBox::new(Orientation::Horizontal, 8);
        let opp_hero_pic = Picture::new();
        opp_hero_pic.set_size_request(HERO_PORTRAIT_PX, HERO_PORTRAIT_PX);
        opp_hero_pic.set_can_shrink(true);
        opp_hero_pic.set_content_fit(gtk4::ContentFit::Cover);
        opp_hero_pic.add_css_class("ps-hero-portrait");
        opp_hero_pic.set_valign(gtk4::Align::Center);
        opp_hero_pic.set_visible(false);

        let opp_hdr_col = GtkBox::new(Orientation::Vertical, 1);
        opp_hdr_col.set_hexpand(true);
        let opp_header_title = Label::new(Some(tr("Opponent")));
        opp_header_title.add_css_class("ps-title");
        opp_header_title.set_xalign(0.0);
        opp_header_title.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        let opp_header_arch = Label::new(None);
        opp_header_arch.add_css_class("ps-archetype");
        opp_header_arch.set_xalign(0.0);
        let opp_header_sub = Label::new(None);
        opp_header_sub.add_css_class("ps-subtitle");
        opp_header_sub.set_xalign(0.0);
        opp_hdr_col.append(&opp_header_title);
        opp_hdr_col.append(&opp_header_arch);
        opp_hdr_col.append(&opp_header_sub);

        opp_min_btn.set_valign(gtk4::Align::Start);
        opp_hdr_row.append(&opp_hero_pic);
        opp_hdr_row.append(&opp_hdr_col);
        opp_hdr_row.append(&opp_min_btn);
        opp_outer.append(&opp_hdr_row);

        let opp_scroll = ScrolledWindow::builder()
            .hscrollbar_policy(PolicyType::Never)
            .vscrollbar_policy(PolicyType::Automatic)
            .min_content_height(90)
            .max_content_height(620)
            .propagate_natural_height(true)
            .build();
        let opp_list_box = GtkBox::new(Orientation::Vertical, 3);
        opp_scroll.set_child(Some(&opp_list_box));
        opp_outer.append(&opp_scroll);
        opp_window.set_child(Some(&opp_root));

        // 3b. On-board Opponent Hand Special-Card Badges (10 click-through slots)
        let mut opp_hand_windows = Vec::with_capacity(10);
        for _ in 0..10 {
            let win = Window::builder()
                .title("PenguinStone Opponent Hand Badge")
                .decorated(false)
                .resizable(false)
                .build();
            win.init_layer_shell();
            win.set_layer(Layer::Overlay);
            win.set_namespace("penguinstone-constructed-opp-hand");
            win.set_exclusive_zone(-1);
            win.set_keyboard_mode(KeyboardMode::None);
            win.set_anchor(Edge::Top, true);
            win.set_anchor(Edge::Left, true);
            win.set_anchor(Edge::Right, false);
            win.set_anchor(Edge::Bottom, false);
            win.add_css_class("ps-hand-window");
            let pill = Label::new(None);
            pill.add_css_class("ps-hand-slot");
            win.set_child(Some(&pill));
            crate::ui::layer::set_click_through(&win, true);
            win.set_visible(false);
            opp_hand_windows.push((win, pill));
        }

        // 3c. On-board Mulligan Winrate Card Badges (4 click-through slots, HSMonk)
        let mut mulligan_card_windows = Vec::with_capacity(4);
        for _ in 0..4 {
            let win = Window::builder()
                .title("PenguinStone Mulligan Badge")
                .decorated(false)
                .resizable(false)
                .build();
            win.init_layer_shell();
            win.set_layer(Layer::Overlay);
            win.set_namespace("penguinstone-constructed-mulligan-card");
            win.set_exclusive_zone(-1);
            win.set_keyboard_mode(KeyboardMode::None);
            win.set_anchor(Edge::Top, true);
            win.set_anchor(Edge::Left, true);
            win.set_anchor(Edge::Right, false);
            win.set_anchor(Edge::Bottom, false);
            win.add_css_class("ps-mulligan-card-window");

            let card_box = GtkBox::new(Orientation::Vertical, 2);
            card_box.add_css_class("ps-mulligan-card");
            card_box.set_size_request(186, -1);

            let row1 = GtkBox::new(Orientation::Horizontal, 6);
            let verdict_lbl = Label::new(None);
            verdict_lbl.add_css_class("ps-mulligan-verdict");
            verdict_lbl.set_halign(gtk4::Align::Start);
            let wr_lbl = Label::new(None);
            wr_lbl.add_css_class("ps-mulligan-wr");
            wr_lbl.set_hexpand(true);
            wr_lbl.set_xalign(1.0);
            row1.append(&verdict_lbl);
            row1.append(&wr_lbl);

            let row2 = GtkBox::new(Orientation::Horizontal, 6);
            let impact_lbl = Label::new(None);
            impact_lbl.add_css_class("ps-mulligan-impact");
            impact_lbl.set_xalign(0.0);
            impact_lbl.set_hexpand(true);
            let kept_lbl = Label::new(None);
            kept_lbl.add_css_class("ps-mulligan-kept");
            kept_lbl.set_xalign(1.0);
            row2.append(&impact_lbl);
            row2.append(&kept_lbl);

            let meta_lbl = Label::new(None);
            meta_lbl.add_css_class("ps-mulligan-meta");
            meta_lbl.set_xalign(0.0);

            card_box.append(&row1);
            card_box.append(&row2);
            card_box.append(&meta_lbl);
            win.set_child(Some(&card_box));
            crate::ui::layer::set_click_through(&win, true);
            win.set_visible(false);

            mulligan_card_windows.push(MulliganCardSlotWidgets {
                win,
                card_box,
                verdict_lbl,
                wr_lbl,
                impact_lbl,
                kept_lbl,
                meta_lbl,
            });
        }

        // 3d. Compact Clickable Mulligan Header Bar (archetype + matchup toggle + refresh)
        let mh_win = Window::builder()
            .title("PenguinStone Mulligan Header")
            .decorated(false)
            .resizable(false)
            .build();
        mh_win.init_layer_shell();
        mh_win.set_layer(Layer::Overlay);
        mh_win.set_namespace("penguinstone-constructed-mulligan-header");
        mh_win.set_exclusive_zone(-1);
        mh_win.set_keyboard_mode(KeyboardMode::None);
        mh_win.set_anchor(Edge::Top, true);
        mh_win.set_anchor(Edge::Left, true);
        mh_win.set_anchor(Edge::Right, false);
        mh_win.set_anchor(Edge::Bottom, false);
        mh_win.add_css_class("ps-mulligan-card-window");

        let mh_box = GtkBox::new(Orientation::Horizontal, 6);
        mh_box.add_css_class("ps-mulligan-bar");

        let mh_title = Label::new(Some(tr("HSMonk Mulligan")));
        mh_title.add_css_class("ps-mulligan-bar-title");

        let mh_prev = Label::new(Some("‹"));
        mh_prev.add_css_class("ps-bar-btn");
        mh_prev.set_visible(false);
        let mh_next = Label::new(Some("›"));
        mh_next.add_css_class("ps-bar-btn");
        mh_next.set_visible(false);

        let mh_mode = Label::new(Some(tr("All Classes")));
        mh_mode.add_css_class("ps-bar-btn");

        let mh_refresh = Label::new(Some("↻"));
        mh_refresh.add_css_class("ps-bar-btn");

        mh_box.append(&mh_title);
        mh_box.append(&mh_prev);
        mh_box.append(&mh_next);
        mh_box.append(&mh_mode);
        mh_box.append(&mh_refresh);
        mh_win.set_child(Some(&mh_box));
        mh_win.set_visible(false);

        // Wire mulligan header button actions
        {
            let tx = action_tx.clone();
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                let _ = tx.send(ConstructedUiAction::CycleMulliganArchetype(-1));
            });
            mh_prev.add_controller(click);
        }
        {
            let tx = action_tx.clone();
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                let _ = tx.send(ConstructedUiAction::CycleMulliganArchetype(1));
            });
            mh_next.add_controller(click);
        }
        {
            let tx = action_tx.clone();
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                let _ = tx.send(ConstructedUiAction::ToggleMulliganMatchupMode);
            });
            mh_mode.add_controller(click);
        }
        {
            let tx = action_tx.clone();
            let click = GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                let _ = tx.send(ConstructedUiAction::RefreshMulliganStats);
            });
            mh_refresh.add_controller(click);
        }

        let mulligan_header = MulliganHeaderWidgets {
            win: mh_win,
            title_lbl: mh_title,
            prev_btn: mh_prev,
            next_btn: mh_next,
            mode_btn: mh_mode,
        };

        // 4. Counters Strip Window (movable; toggled from PenguinStone Hub)
        let counters_window = build_overlay_window(
            "PenguinStone Constructed Counters",
            "penguinstone-constructed-counters",
            true,
            false,
            false,
        );
        let counters_box = GtkBox::new(Orientation::Horizontal, 6);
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
        let hero_art = Arc::new(CardArtService::new());
        let tile_cache = Rc::new(RefCell::new(HashMap::new()));
        let card_popup = Rc::new(ConstructedCardPopup::new());

        let suite = Rc::new(Self {
            bar_window,
            bar_mode_label,
            deck_window,
            deck_scroll,
            deck_hero_pic,
            deck_hero_id: RefCell::new(String::new()),
            deck_header_title,
            deck_header_sub,
            deck_header_stats,
            deck_list_box,
            opp_window,
            opp_scroll,
            opp_hero_pic,
            opp_hero_id: RefCell::new(String::new()),
            opp_header_title,
            opp_header_arch,
            opp_header_sub,
            opp_list_box,
            opp_hand_windows,
            mulligan_card_windows,
            mulligan_header,
            counters_window,
            counters_box,
            card_tiles,
            hero_art,
            tile_cache,
            card_popup,
            action_tx,
            latest_snapshot: RefCell::new(None),
            current_geometry: RefCell::new(None),
            last_placed_geometry: RefCell::new(None),
            last_deck_height: Cell::new(0),
            last_opp_height: Cell::new(0),
            last_layout_rev: Cell::new(user_layout::rev()),
            is_preview: Cell::new(false),
            visible: Cell::new(false),
        });

        // Keep geometry synced with GAME_GEOMETRY and live-apply Hub setting toggles
        let weak = Rc::downgrade(&suite);
        glib::timeout_add_local(Duration::from_millis(350), move || match weak.upgrade() {
            Some(s) => {
                if s.visible.get() {
                    let rev = user_layout::rev();
                    if rev != s.last_layout_rev.get() {
                        s.last_layout_rev.set(rev);
                        s.card_popup.hide();
                        let snap_clone = s.latest_snapshot.borrow().clone();
                        if let Some(snap) = snap_clone {
                            s.apply_snapshot(snap);
                        } else {
                            s.sync_visibility(false, false);
                        }
                    }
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
        // Keep CONSTRUCTED_ACTIVE false during Play-screen deck preview so
        // hs_memory continues polling the selected deck as the player clicks decks.
        set_constructed_active(active && !snap.preview);
        if !active {
            *self.latest_snapshot.borrow_mut() = None;
            self.hide();
            return;
        }
        self.is_preview.set(snap.preview);

        // --- Top-right Penguin + Turn Pill ---
        if !snap.preview && snap.turn_round > 0 {
            self.bar_mode_label
                .set_text(&trf("🐧 Turn: {}", &[&snap.turn_round]));
        } else {
            self.bar_mode_label.set_text("🐧");
        }

        // --- Hero Portraits ---
        self.load_hero_portrait(&self.deck_hero_pic, &self.deck_hero_id, &snap.player_hero_card_id);
        self.load_hero_portrait(&self.opp_hero_pic, &self.opp_hero_id, &snap.opponent_hero_card_id);

        // --- Player Deck Panel ---
        let deck_title = if snap.view.deck_name.is_empty() {
            if snap.player_class_display.is_empty() {
                tr("Your Deck").to_string()
            } else {
                trf("{} Deck", &[&tr_shared(&snap.player_class_display)])
            }
        } else {
            tr_deck(&snap.view.deck_name)
        };
        self.deck_header_title.set_text(&deck_title);
        if snap.preview {
            self.deck_header_sub.set_visible(false);
            if let Some(ref stats) = snap.deck_stats {
                self.deck_header_stats.set_text(&stats.compact_summary());
            } else {
                self.deck_header_stats.set_text("0-0");
            }
            self.deck_header_stats.set_visible(true);
        } else {
            self.deck_header_sub.set_text(&trf(
                "Deck: {} · Hand: {}",
                &[&snap.view.remaining_total, &snap.view.my_hand_count],
            ));
            self.deck_header_sub.set_visible(true);
            if let Some(ref stats) = snap.deck_stats {
                if stats.total() > 0 {
                    self.deck_header_stats.set_text(&stats.compact_summary());
                    self.deck_header_stats.set_visible(true);
                } else {
                    self.deck_header_stats.set_visible(false);
                }
            } else {
                self.deck_header_stats.set_visible(false);
            }
        }

        clear_box(&self.deck_list_box);
        if snap.view.rows.is_empty() {
            let hint = Label::new(Some(tr("Waiting for decklist from game...")));
            hint.add_css_class("ps-subtitle");
            hint.set_wrap(true);
            hint.set_xalign(0.0);
            self.deck_list_box.append(&hint);
        } else {
            let fade_drawn = user_layout::std_fade_drawn_cards();
            for row in &snap.view.rows {
                if !snap.preview && !fade_drawn && row.remaining == 0 {
                    continue;
                }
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
                    lbl.set_tooltip_text(Some(&trf("Source: {}", &[&eff.source_name])));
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
            tr("Opponent").to_string()
        } else {
            tr_shared(&snap.view.opponent_name).to_string()
        };
        self.opp_header_title.set_text(&opp_title);
        if snap.opponent_archetype.is_empty() {
            self.opp_header_arch.set_text(tr_shared(&snap.opponent_class_display));
            self.opp_header_arch
                .set_visible(!snap.opponent_class_display.is_empty());
        } else {
            self.opp_header_arch.set_text(&format!(
                "{} · {}",
                tr_shared(&snap.opponent_class_display), tr_shared(&snap.opponent_archetype)
            ));
            self.opp_header_arch.set_visible(true);
        }
        self.opp_header_sub.set_text(&trf(
                "Deck: {} · Hand: {}",
                &[&snap.view.opp_remaining_total, &snap.view.opponent_hand_slots.len()],
            ));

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

    fn load_hero_portrait(&self, pic: &Picture, current_id: &RefCell<String>, card_id: &str) {
        if card_id.is_empty() {
            pic.set_visible(false);
            current_id.borrow_mut().clear();
            return;
        }
        pic.set_visible(true);
        pic.set_halign(gtk4::Align::Start);
        pic.set_valign(gtk4::Align::Center);
        pic.set_hexpand(false);
        pic.set_vexpand(false);
        if *current_id.borrow() == card_id {
            return;
        }
        *current_id.borrow_mut() = card_id.to_string();
        let cached = self.hero_art.cache_path(card_id);
        if cached.is_file() {
            if let Ok(pb) = gdk_pixbuf::Pixbuf::from_file_at_scale(
                &cached,
                HERO_PORTRAIT_PX,
                HERO_PORTRAIT_PX,
                true,
            ) {
                pic.set_paintable(Some(&gdk4::Texture::for_pixbuf(&pb)));
            }
        } else {
            pic.set_paintable(None::<&gdk4::Paintable>);
            let art = Arc::clone(&self.hero_art);
            let id = card_id.to_string();
            let weak = pic.downgrade();
            glib::spawn_future_local(async move {
                if let Ok(path) = art.get(&id).await {
                    if let (Some(p), Ok(pb)) = (
                        weak.upgrade(),
                        gdk_pixbuf::Pixbuf::from_file_at_scale(
                            &path,
                            HERO_PORTRAIT_PX,
                            HERO_PORTRAIT_PX,
                            true,
                        ),
                    ) {
                        p.set_paintable(Some(&gdk4::Texture::for_pixbuf(&pb)));
                    }
                }
            });
        }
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
        self.is_preview.set(false);
        *self.last_placed_geometry.borrow_mut() = None;
        self.last_deck_height.set(0);
        self.last_opp_height.set(0);
        set_constructed_active(false);
        self.card_popup.hide();
        self.bar_window.set_visible(false);
        self.deck_window.set_visible(false);
        self.opp_window.set_visible(false);
        self.counters_window.set_visible(false);
        self.hide_opp_hand_overlay();
        self.hide_mulligan_overlay();
    }

    fn hide_mulligan_overlay(&self) {
        if self.mulligan_header.win.is_visible() {
            self.mulligan_header.win.set_visible(false);
        }
        for slot in &self.mulligan_card_windows {
            if slot.win.is_visible() {
                slot.win.set_visible(false);
            }
        }
    }

    /// Position click-through HSMonk mulligan stat badges directly above each
    /// offered opening-hand card (3 cards going first, 4 going second), plus a
    /// compact top-center control bar for toggling matchup vs All Classes.
    fn update_mulligan_overlay(&self, game: &WindowGeometry) {
        if !self.visible.get() || self.is_preview.get() || !user_layout::std_mulligan_visible() {
            self.hide_mulligan_overlay();
            return;
        }
        let snap_ref = self.latest_snapshot.borrow();
        let Some(snap) = snap_ref.as_ref() else {
            self.hide_mulligan_overlay();
            return;
        };
        let m = &snap.mulligan;
        if !m.active {
            self.hide_mulligan_overlay();
            return;
        }

        let game_w = game.width as f64 * 1080.0 / game.height.max(1) as f64;

        // 1. Compact Header Bar centered near top-center (above Hearthstone's "Starting Hand" banner)
        let title_text = if m.fetching {
            m.status
                .as_deref()
                .map(|s| tr_shared(s).to_string())
                .unwrap_or_else(|| tr("HSMonk · Loading...").to_string())
        } else if !m.archetype_name.is_empty() {
            let base_str = m
                .base_wr_pct
                .map(|b| trf(" · Base {}%", &[&format!("{b:.1}")]))
                .unwrap_or_default();
            format!("{} ({}%){base_str}", m.archetype_name, m.match_pct)
        } else {
            m.status
                .as_deref()
                .map(|s| tr_shared(s).to_string())
                .unwrap_or_else(|| tr("HSMonk · No archetype match").to_string())
        };
        self.mulligan_header.title_lbl.set_text(&title_text);

        let show_cycle = m.candidate_count > 1;
        self.mulligan_header.prev_btn.set_visible(show_cycle);
        self.mulligan_header.next_btn.set_visible(show_cycle);

        let matchup_active = m.use_matchup_mode && m.has_opponent_tab;
        let mode_label = if matchup_active && !m.opponent_class_display.is_empty() {
            trf("vs {}", &[&tr_shared(&m.opponent_class_display)])
        } else {
            tr("All Classes").to_string()
        };
        self.mulligan_header.mode_btn.set_text(&mode_label);
        set_pill_active(&self.mulligan_header.mode_btn, matchup_active);

        let header_w_est = 360.0;
        let hx = ((game_w - header_w_est) * 0.5).max(16.0);
        game_anchor::place(
            &self.mulligan_header.win,
            game,
            GameAnchor::TopLeft { x: hx, y: 46.0 },
        );
        if !self.mulligan_header.win.is_visible() {
            self.mulligan_header.win.set_visible(true);
        }
        game_anchor::refit(&self.mulligan_header.win);

        // 2. Per-card click-through stat badges directly above each offered mulligan card
        let n = m.cards.len().min(self.mulligan_card_windows.len());
        if n == 0 || m.archetype_name.is_empty() {
            for slot in &self.mulligan_card_windows {
                if slot.win.is_visible() {
                    slot.win.set_visible(false);
                }
            }
            return;
        }

        // Hearthstone's mulligan card fan in 1080p game-space coordinates:
        // Going first (3 cards): evenly spaced around center, wider pitch (~315px).
        // Going second (4 cards): slightly tighter pitch (~262px) because The Coin sits on the right.
        let (cx, pitch, badge_w) = if n <= 3 {
            (game_w * 0.50, 315.0, 192.0)
        } else {
            (game_w * 0.465, 255.0, 186.0)
        };
        let badge_y = 192.0;

        for (i, slot) in self.mulligan_card_windows.iter().enumerate() {
            if i >= n {
                if slot.win.is_visible() {
                    slot.win.set_visible(false);
                }
                continue;
            }
            let card = &m.cards[i];
            slot.card_box.set_size_request(badge_w as i32, -1);

            for cls in ["keep", "depends", "toss"] {
                slot.card_box.remove_css_class(cls);
                slot.verdict_lbl.remove_css_class(cls);
                slot.wr_lbl.remove_css_class(cls);
            }
            slot.impact_lbl.remove_css_class("pos");
            slot.impact_lbl.remove_css_class("neg");

            if let Some(wr) = card.mulligan_wr_pct {
                let (v_cls, v_txt) = match card.verdict.as_str() {
                    "keep" => (Some("keep"), "KEEP"),
                    "toss" => (Some("toss"), "TOSS"),
                    _ => (Some("depends"), "SITUATIONAL"),
                };
                if let Some(c) = v_cls {
                    slot.card_box.add_css_class(c);
                    slot.verdict_lbl.add_css_class(c);
                    slot.wr_lbl.add_css_class(c);
                }
                slot.verdict_lbl.set_text(tr(v_txt));
                slot.wr_lbl.set_text(&format!("{wr:.1}%"));

                if let Some(imp) = card.impact_pct {
                    let sign = if imp >= 0.0 { "+" } else { "" };
                    slot.impact_lbl.set_text(&trf("{}% wr", &[&format!("{sign}{imp:.1}")]));
                    if imp >= 0.5 {
                        slot.impact_lbl.add_css_class("pos");
                    } else if imp <= -0.5 {
                        slot.impact_lbl.add_css_class("neg");
                    }
                } else {
                    slot.impact_lbl.set_text("");
                }

                if let Some(kept) = card.kept_pct {
                    slot.kept_lbl.set_text(&trf("Kept {}%", &[&format!("{kept:.0}")]));
                } else {
                    slot.kept_lbl.set_text(tr("Kept —"));
                }

                let n_str = if card.sample_size >= 1000 {
                    format!("{:.1}k", f64::from(card.sample_size) / 1000.0)
                } else {
                    card.sample_size.to_string()
                };
                let drawn = card
                    .drawn_wr_pct
                    .map(|d| trf(" · Drawn {}%", &[&format!("{d:.0}")]))
                    .unwrap_or_default();
                let all_tag = if card.fell_back_to_all { tr(" (All)") } else { "" };
                slot.meta_lbl.set_text(&trf("{}g{}{}", &[&n_str, &drawn, &all_tag]));
            } else {
                slot.verdict_lbl.set_text(tr("NO DATA"));
                slot.wr_lbl.set_text("—");
                slot.impact_lbl.set_text("");
                slot.kept_lbl.set_text("");
                slot.meta_lbl.set_text(&truncate_badge_label(&card.name, 20));
            }

            let offset = i as f64 - (n as f64 - 1.0) / 2.0;
            let x = (cx + offset * pitch - badge_w * 0.5).clamp(16.0, (game_w - badge_w - 16.0).max(16.0));
            game_anchor::place(&slot.win, game, GameAnchor::TopLeft { x, y: badge_y });
            if !slot.win.is_visible() {
                slot.win.set_visible(true);
            }
            game_anchor::refit(&slot.win);
        }
    }

    fn hide_opp_hand_overlay(&self) {
        for (win, _) in &self.opp_hand_windows {
            if win.is_visible() {
                win.set_visible(false);
            }
        }
    }

    /// Position click-through special-card badges (Coin, revealed, generated)
    /// directly over the opponent's card fan at the top-center of the board.
    fn update_opp_hand_overlay(&self, game: &WindowGeometry) {
        if !self.visible.get() || self.is_preview.get() || !user_layout::std_opp_visible() {
            self.hide_opp_hand_overlay();
            return;
        }
        let snap_ref = self.latest_snapshot.borrow();
        let Some(snap) = snap_ref.as_ref() else {
            self.hide_opp_hand_overlay();
            return;
        };
        let slots = &snap.view.opponent_hand_slots;
        let n = slots.len().min(self.opp_hand_windows.len());
        if n == 0 {
            self.hide_opp_hand_overlay();
            return;
        }

        let game_w = game.width as f64 * 1080.0 / game.height.max(1) as f64;
        // Hearthstone's opponent hand sits top-center, slightly left of center
        // because the right side holds the end-turn button and deck stack.
        let cx = game_w * 0.476;
        let pitch = if n <= 4 {
            78.0
        } else {
            (440.0 / (n - 1) as f64).min(78.0)
        };

        for (i, (win, pill)) in self.opp_hand_windows.iter().enumerate() {
            if i >= n {
                if win.is_visible() {
                    win.set_visible(false);
                }
                continue;
            }
            let Some((cls, text)) = format_special_hand_badge(&slots[i]) else {
                if win.is_visible() {
                    win.set_visible(false);
                }
                continue;
            };
            pill.set_text(&text);
            pill.remove_css_class("coin");
            pill.remove_css_class("known");
            pill.remove_css_class("created");
            pill.add_css_class(cls);

            let offset = i as f64 - (n as f64 - 1.0) / 2.0;
            let x = (cx + offset * pitch - 30.0).clamp(16.0, (game_w - 96.0).max(16.0));
            let y = 20.0 + offset.abs() * 2.5;
            game_anchor::place(win, game, GameAnchor::TopLeft { x, y });
            if !win.is_visible() {
                win.set_visible(true);
            }
            game_anchor::refit(win);
        }
    }

    fn sync_visibility(&self, refit_deck: bool, refit_opp: bool) {
        if !self.visible.get() {
            return;
        }
        let geom = (*self.current_geometry.borrow())
            .or_else(|| GAME_GEOMETRY.lock().ok().and_then(|g| *g))
            .filter(|g| g.width >= 200 && g.height >= 200);

        let preview = self.is_preview.get();

        let want_bar = !preview;
        if self.bar_window.is_visible() != want_bar {
            self.bar_window.set_visible(want_bar);
        }
        let want_deck = if preview {
            user_layout::std_deck_preview_visible()
        } else {
            user_layout::std_deck_visible()
        };
        if self.deck_window.is_visible() != want_deck {
            self.deck_window.set_visible(want_deck);
        }
        let want_opp = !preview && user_layout::std_opp_visible();
        if self.opp_window.is_visible() != want_opp {
            self.opp_window.set_visible(want_opp);
        }
        let has_counters = self.counters_box.first_child().is_some();
        let want_counters = !preview && user_layout::std_counters_visible() && has_counters;
        if self.counters_window.is_visible() != want_counters {
            self.counters_window.set_visible(want_counters);
        }

        if let Some(g) = geom {
            self.place_all(&g, false);
            if refit_deck && self.deck_window.is_visible() {
                game_anchor::refit(&self.deck_window);
            }
            if refit_opp && self.opp_window.is_visible() {
                game_anchor::refit(&self.opp_window);
            }
        } else {
            self.hide_opp_hand_overlay();
            self.hide_mulligan_overlay();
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
        self.update_opp_hand_overlay(game);
        self.update_mulligan_overlay(game);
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
    let hdr = Label::new(Some(tr_shared(title)));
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
        assert_eq!(
            format_special_hand_badge(&coin),
            Some(("coin", "Coin".into()))
        );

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
        assert_eq!(
            format_special_hand_badge(&created),
            Some(("created", "✦ Azalina".into()))
        );

        let plain_draw = OppHandSlot {
            label: "?".into(),
            known: false,
            origin: String::new(),
            creator_card_id: String::new(),
            cost: -1,
            card_id: String::new(),
            rarity: String::new(),
            turn: Some(2),
            from_mulligan: false,
            is_coin: false,
            pos: 1,
        };
        assert_eq!(format_special_hand_badge(&plain_draw), None);
    }

    #[test]
    fn css_contains_constructed_classes() {
        let css = constructed_overlay_css();
        assert!(css.contains(".ps-card-row"));
        assert!(css.contains(".ps-secret-row"));
        assert!(css.contains(".ps-counter-pill"));
    }
}
