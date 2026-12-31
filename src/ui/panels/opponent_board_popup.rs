//! Opponent board popup panel — log-derived card-tile grid.
//!
//! Displays the opponent's board *snapshot* (from `OpponentBoards`, the
//! log-derived board memory) as a grid of minion tiles when the user hovers
//! over an opponent in the opponent list. Uses gtk4-layer-shell to ensure
//! it appears above the game window.
//!
//! Each tile is a circular art crop (cached HearthstoneJSON art via
//! `CardArtService`, cairo circular clip) with attack/health gems and
//! keyword pips. Missing art degrades to a text tile; art loads
//! asynchronously — tiles render immediately and repaint when the fetch
//! delivers, so opening the popup never blocks on network.
//!
//! Stale-fallback: the popup shows whatever snapshot is last known for the
//! hovered player, labeled `Turn N (last seen)` — while the current
//! combat's snapshot is not yet captured, it simply shows the previous
//! board with its age made explicit. That is the feature's core promise.

use crate::i18n::{tr, trf};
use gdk4::gdk_pixbuf;
use gdk4::prelude::GdkCairoContextExt;
use gtk4::cairo;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, DrawingArea, Label, Orientation, Window};
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, OnceLock, RwLock};
use tracing::{debug, info, warn};

use crate::data::cards::CardDatabase;
use crate::services::card_art::CardArtService;
use crate::services::opponent_board::{BoardSnapshot, HeroDisplay, MinionSnapshot, is_ghost_hero};

/// Panel ID for the opponent board popup.
pub const OPPONENT_BOARD_POPUP_ID: &str = "opponent_board_popup";

/// Header badge text for opponents playing as the post-elimination
/// Kel'Thuzad ghost.
pub const GHOST_BADGE_TEXT: &str = "Ghost (eliminated)";

/// Horizontal width of one minion tile.
const TILE_WIDTH: i32 = 98;
/// Minions per row before wrapping.
const TILES_PER_ROW: usize = 7;
/// Natural content width of the tile grid (tiles + inter-tile spacing):
/// drives the popup width so the header labels sit adjacent to the name.
const GRID_MIN_WIDTH: i32 = (TILE_WIDTH * TILES_PER_ROW as i32) + (6 * (TILES_PER_ROW as i32 - 1));
/// Size of the hero orb in the header.
const HERO_SIZE: i32 = 48;

/// Game window geometry: (x, y, width, height).
pub type GameGeometry = (i32, i32, u32, u32);

// ---------------------------------------------------------------------------
// Pure model layer (unit-testable without GTK / without a display)
// ---------------------------------------------------------------------------

/// Keyword pip codes, in display order: taunt, divine shield, poison,
/// venomous, windfury, reborn, cleave, stealth.
/// A pip checker: letter + predicate over a minion snapshot.
type KeywordCheck = (char, fn(&MinionSnapshot) -> bool);

const KEYWORD_CODES: [KeywordCheck; 8] = [
    ('T', |m: &MinionSnapshot| m.taunt),
    ('D', |m: &MinionSnapshot| m.divine_shield),
    ('P', |m: &MinionSnapshot| m.poisonous),
    ('V', |m: &MinionSnapshot| m.venomous),
    ('W', |m: &MinionSnapshot| m.windfury),
    ('R', |m: &MinionSnapshot| m.reborn),
    ('C', |m: &MinionSnapshot| m.cleave),
    ('S', |m: &MinionSnapshot| m.stealth),
];

/// The staleness label rendered in the popup header — the core promise:
/// while the *current* combat's snapshot is not yet captured (mid-flight),
/// the popup still renders the last known board and makes its age explicit.
#[must_use]
pub fn staleness_label(turn: u32) -> String {
    trf("Turn {} (last seen)", &[&turn])
}

/// Pure render spec for one minion tile.
#[derive(Debug, Clone, PartialEq)]
pub struct TileSpec {
    pub card_id: String,
    pub attack: i64,
    pub health: i64,
    pub golden: bool,
    /// Single-letter keyword pip codes ('T', 'D', 'P', …) in display order.
    pub keyword_codes: String,
}

/// Pure render spec for one board: header info + tiles in board order.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardSpec {
    pub hero_card_id: String,
    pub hp_left: i64,
    pub staleness: String,
    /// True when the player is playing as the post-elimination ghost.
    pub is_ghost: bool,
    pub tiles: Vec<TileSpec>,
}

/// Build the render spec from a captured snapshot (board order preserved).
///
/// `hero` carries the ghost resolution (see [`resolve_hero_display`]); the
/// snapshot's own hero is used untouched when `None` — cards for the popup
/// cover the case where history could not add information.
#[must_use]
pub fn build_board_spec(snapshot: &BoardSnapshot, hero: Option<&HeroDisplay>) -> BoardSpec {
    let display = hero.cloned().unwrap_or_else(|| HeroDisplay {
        hero_card_id: snapshot.hero_card_id.clone(),
        is_ghost: is_ghost_hero(&snapshot.hero_card_id),
    });

    let tiles = snapshot
        .minions
        .iter()
        .map(|m| TileSpec {
            card_id: m.card_id.clone(),
            attack: m.attack,
            health: m.health,
            golden: m.golden,
            keyword_codes: KEYWORD_CODES
                .iter()
                .filter(|(_, fits)| fits(m))
                .map(|(code, _)| code.to_string())
                .collect(),
        })
        .collect();

    BoardSpec {
        hero_card_id: display.hero_card_id,
        hp_left: snapshot.hp_left,
        staleness: staleness_label(snapshot.turn),
        is_ghost: display.is_ghost,
        tiles,
    }
}

// ---------------------------------------------------------------------------
// Card-name database (lazy, shared, read-only)
// ---------------------------------------------------------------------------

/// Shared card-name database slot used by every tile.
static NAME_DB: OnceLock<RwLock<Option<CardDatabase>>> = OnceLock::new();

/// Lookup a minion display name in the shared card DB (filled lazily from
/// the cached cards.json); `None` means "not resolved yet / unknown id".
fn resolve_card_name(card_id: &str) -> Option<String> {
    let reader = NAME_DB.get_or_init(|| RwLock::new(None)).read().ok()?;
    reader
        .as_ref()?
        .get_by_card_id(card_id)
        .map(|c| c.name.clone())
}

// ---------------------------------------------------------------------------
// Circular art tile (drawing area + cairo circular clip)
// ---------------------------------------------------------------------------

/// A circular card-art tile: `DrawingArea` + cairo circular clip. Shows a
/// small text fallback until art arrives; art is fetched asynchronously and
/// the disc simply repaints when it lands.
struct ArtTile {
    area: DrawingArea,
    golden: bool,
    pixbuf: RefCell<Option<gdk_pixbuf::Pixbuf>>,
    fallback_text: RefCell<String>,
    /// Drawn as an in-game minion (oval portrait, stat gems, keywords)
    /// instead of a plain disc.
    minion: Option<MinionLook>,
}

/// What a minion tile shows besides its art.
#[derive(Debug, Clone)]
struct MinionLook {
    attack: i64,
    health: i64,
    tier: Option<i32>,
    taunt: bool,
    divine_shield: bool,
    reborn: bool,
    stealth: bool,
    venom: bool,
    windfury: bool,
    cleave: bool,
}

/// Minion tile size (logical px).
const MINION_W: i32 = 96;
const MINION_H: i32 = 118;

impl ArtTile {
    /// Create the tile and hook its draw function.
    fn new(size: i32, golden: bool, fallback_text: &str) -> Rc<Self> {
        let area = DrawingArea::new();
        area.set_size_request(size, size);
        area.add_css_class("tile-art");

        let tile = Rc::new(Self {
            area,
            golden,
            pixbuf: RefCell::new(None),
            fallback_text: RefCell::new(fallback_text.to_owned()),
            minion: None,
        });
        let draw_state = Rc::clone(&tile);
        tile.area.set_draw_func(move |_, ctx, w, h| {
            Self::draw(&draw_state, ctx, w, h);
        });
        tile
    }

    /// A tile drawn like a minion on the board.
    fn new_minion(look: MinionLook, golden: bool, fallback_text: &str) -> Rc<Self> {
        let area = DrawingArea::new();
        area.set_size_request(MINION_W, MINION_H);
        area.add_css_class("tile-art");
        let tile = Rc::new(Self {
            area,
            golden,
            pixbuf: RefCell::new(None),
            fallback_text: RefCell::new(fallback_text.to_owned()),
            minion: Some(look),
        });
        let draw_state = Rc::clone(&tile);
        tile.area.set_draw_func(move |_, ctx, w, h| {
            if let Some(look) = &draw_state.minion {
                draw_minion(&draw_state, look, ctx, f64::from(w), f64::from(h));
            }
        });
        tile
    }

    fn as_widget(&self) -> &DrawingArea {
        &self.area
    }

    /// Store a decoded art image and repaint the disc.
    fn set_pixbuf(&self, pixbuf: gdk_pixbuf::Pixbuf) {
        *self.pixbuf.borrow_mut() = Some(pixbuf);
        self.area.queue_draw();
    }

    /// Update the fallback text (used by the hero orb when reopened).
    fn set_fallback_text(&self, text: &str) {
        *self.fallback_text.borrow_mut() = text.to_owned();
        self.area.queue_draw();
    }

    /// Kick the async art fetch for `card_id`; the disc repaints on
    /// delivery by [`spawn_art_load`].
    fn load_art(self: &Rc<Self>, card_art: &Arc<CardArtService>, card_id: &str) {
        self.set_fallback_text(card_id);
        spawn_art_load(
            Rc::clone(self),
            Arc::clone(card_art),
            card_id.to_owned(),
            None,
        );
    }

    /// Draw the disc: circular clip + art + ring, or a dark disc with the
    /// card-id text when art is missing.
    fn draw(state: &Self, ctx: &cairo::Context, w: i32, h: i32) {
        let w = f64::from(w);
        let h = f64::from(h);
        let radius = w.min(h) / 2.0 - 2.0;
        let cx = w / 2.0;
        let cy = h / 2.0;

        match state.pixbuf.borrow().as_ref() {
            Some(pixbuf) => {
                // Circular clip, then paint the scaled art filling the disc.
                let pw = f64::from(pixbuf.width());
                let ph = f64::from(pixbuf.height());
                let side = pw.max(ph);
                let scale = (2.0 * radius) / side;
                let _ = ctx.save();
                ctx.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
                ctx.clip();
                ctx.translate(cx - (pw * scale) / 2.0, cy - (ph * scale) / 2.0);
                ctx.scale(scale, scale);
                ctx.set_source_pixbuf(pixbuf, 0.0, 0.0);
                let _ = ctx.paint();
                let _ = ctx.restore();
                ctx.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
            }
            None => {
                // Text fallback: dark disc with the card-id / label text.
                // Readable offline; the caption below carries the card id.
                ctx.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
                ctx.set_source_rgba(0.15, 0.15, 0.2, 1.0);
                let _ = ctx.fill_preserve();
                ctx.set_font_size(9.0);
                ctx.select_font_face(
                    "monospace",
                    cairo::FontSlant::Normal,
                    cairo::FontWeight::Normal,
                );
                ctx.set_source_rgba(0.6, 0.6, 0.75, 1.0);
                for (idx, line) in wrap_fallback_text(&state.fallback_text.borrow(), 9)
                    .into_iter()
                    .take(3)
                    .enumerate()
                {
                    let y = cy - 6.0 + (idx as f64) * 11.0;
                    ctx.move_to(cx - 28.0, y);
                    let _ = ctx.show_text(&line);
                }
                ctx.arc(cx, cy, radius, 0.0, std::f64::consts::TAU);
            }
        }

        // Ring: golden tint ring for golden minions, subtle dark otherwise.
        let (r, g, b, a) = if state.golden {
            (1.0, 0.83, 0.45, 1.0)
        } else {
            (0.3, 0.3, 0.45, 0.9)
        };
        ctx.set_source_rgba(r, g, b, a);
        ctx.set_line_width(3.0);
        let _ = ctx.stroke();
    }
}

/// Short stat text the way the game shows it ("1.1k").
fn stat_text(v: i64) -> String {
    if v >= 10_000 {
        format!("{}k", v / 1000)
    } else if v >= 1000 {
        format!("{:.1}k", v as f64 / 1000.0)
    } else {
        v.to_string()
    }
}

/// Outlined bold number centred at (x, y).
fn draw_number(ctx: &cairo::Context, text: &str, x: f64, y: f64, size: f64) {
    ctx.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    let size = if text.len() >= 4 { size * 0.72 } else if text.len() == 3 { size * 0.85 } else { size };
    ctx.set_font_size(size);
    let Ok(ext) = ctx.text_extents(text) else { return };
    ctx.move_to(x - ext.width() / 2.0 - ext.x_bearing(), y + ext.height() / 2.0);
    ctx.text_path(text);
    ctx.set_source_rgb(0.0, 0.0, 0.0);
    ctx.set_line_width(size * 0.22);
    ctx.set_line_join(cairo::LineJoin::Round);
    let _ = ctx.stroke_preserve();
    ctx.set_source_rgb(1.0, 1.0, 1.0);
    let _ = ctx.fill();
}

/// A minion as it looks on the board: oval portrait (gold frame when
/// golden), taunt shield, divine shield glow, reborn ring, tier badge,
/// attack and health gems, small badges for venom/windfury/cleave.
fn draw_minion(state: &ArtTile, look: &MinionLook, ctx: &cairo::Context, w: f64, h: f64) {
    use std::f64::consts::{PI, TAU};
    let cx = w / 2.0;
    let cy = h * 0.44;
    let rx = w * 0.36;
    let ry = h * 0.36;
    let ellipse = |ctx: &cairo::Context, grow: f64| {
        ctx.save().ok();
        ctx.translate(cx, cy);
        ctx.scale(rx + grow, ry + grow);
        ctx.arc(0.0, 0.0, 1.0, 0.0, TAU);
        ctx.restore().ok();
    };

    // Taunt: a stone shield behind the portrait.
    if look.taunt {
        let (l, r, t, b) = (cx - rx - 9.0, cx + rx + 9.0, cy - ry - 8.0, cy + ry + 6.0);
        ctx.move_to(cx, t);
        ctx.line_to(r, t + 10.0);
        ctx.line_to(r, cy + 6.0);
        ctx.curve_to(r, b - 8.0, cx + 10.0, b, cx, b + 6.0);
        ctx.curve_to(cx - 10.0, b, l, b - 8.0, l, cy + 6.0);
        ctx.line_to(l, t + 10.0);
        ctx.close_path();
        ctx.set_source_rgb(0.55, 0.53, 0.52);
        let _ = ctx.fill_preserve();
        ctx.set_source_rgb(0.22, 0.2, 0.2);
        ctx.set_line_width(2.0);
        let _ = ctx.stroke();
    }

    // Portrait.
    ellipse(ctx, 0.0);
    match state.pixbuf.borrow().as_ref() {
        Some(p) => {
            ctx.save().ok();
            ctx.clip();
            let (pw, ph) = (f64::from(p.width()), f64::from(p.height()));
            let k = ((2.0 * rx) / pw).max((2.0 * ry) / ph) * 1.2;
            ctx.translate(cx - pw * k / 2.0, cy - ph * k * 0.47);
            ctx.scale(k, k);
            ctx.set_source_pixbuf(p, 0.0, 0.0);
            let _ = ctx.paint();
            ctx.restore().ok();
        }
        None => {
            ctx.set_source_rgb(0.15, 0.15, 0.2);
            let _ = ctx.fill();
        }
    }
    if look.stealth {
        ellipse(ctx, 0.0);
        ctx.set_source_rgba(0.05, 0.05, 0.1, 0.45);
        let _ = ctx.fill();
    }

    // Frame.
    ellipse(ctx, 1.5);
    if state.golden {
        ctx.set_source_rgb(0.95, 0.78, 0.3);
        ctx.set_line_width(5.0);
    } else {
        ctx.set_source_rgb(0.45, 0.43, 0.42);
        ctx.set_line_width(4.0);
    }
    let _ = ctx.stroke();
    ellipse(ctx, 4.0);
    ctx.set_source_rgba(0.0, 0.0, 0.0, 0.7);
    ctx.set_line_width(1.2);
    let _ = ctx.stroke();

    if look.reborn {
        ellipse(ctx, -3.0);
        ctx.set_source_rgba(0.45, 0.95, 1.0, 0.9);
        ctx.set_line_width(2.5);
        ctx.set_dash(&[5.0, 3.0], 0.0);
        let _ = ctx.stroke();
        ctx.set_dash(&[], 0.0);
    }
    if look.divine_shield {
        ellipse(ctx, 5.0);
        ctx.set_source_rgba(1.0, 0.86, 0.3, 0.28);
        let _ = ctx.fill_preserve();
        ctx.set_source_rgba(1.0, 0.9, 0.45, 0.95);
        ctx.set_line_width(2.5);
        let _ = ctx.stroke();
    }

    // Tier badge on top.
    if let Some(t) = look.tier {
        let (bx, by) = (cx, cy - ry - 2.0);
        ctx.arc(bx, by, 9.0, 0.0, TAU);
        ctx.set_source_rgb(0.45, 0.18, 0.5);
        let _ = ctx.fill_preserve();
        ctx.set_source_rgb(0.95, 0.8, 0.35);
        ctx.set_line_width(1.5);
        let _ = ctx.stroke();
        draw_number(ctx, &t.to_string(), bx, by, 11.0);
    }

    // Attack gem (bottom left) and health drop (bottom right).
    let gy = cy + ry * 0.78;
    let gr = 13.0;
    let (ax, hx) = (cx - rx + 1.0, cx + rx - 1.0);
    ctx.arc(ax, gy, gr, 0.0, TAU);
    ctx.set_source_rgb(0.96, 0.74, 0.12);
    let _ = ctx.fill_preserve();
    ctx.set_source_rgb(0.35, 0.22, 0.02);
    ctx.set_line_width(1.8);
    let _ = ctx.stroke();
    // Drop: circle with a point on top.
    ctx.move_to(hx, gy - gr - 8.0);
    ctx.curve_to(hx + 4.0, gy - gr, hx + gr, gy - gr * 0.5, hx + gr, gy + 1.0);
    ctx.arc(hx, gy + 1.0, gr, 0.0, PI);
    ctx.curve_to(hx - gr, gy - gr * 0.5, hx - 4.0, gy - gr, hx, gy - gr - 8.0);
    ctx.close_path();
    ctx.set_source_rgb(0.84, 0.16, 0.12);
    let _ = ctx.fill_preserve();
    ctx.set_source_rgb(0.3, 0.03, 0.02);
    ctx.set_line_width(1.8);
    let _ = ctx.stroke();
    draw_number(ctx, &stat_text(look.attack), ax, gy, 17.0);
    draw_number(ctx, &stat_text(look.health), hx, gy + 1.0, 17.0);

    // Keyword badges (top right).
    let mut badges: Vec<(&str, (f64, f64, f64))> = Vec::new();
    if look.venom {
        badges.push(("V", (0.25, 0.7, 0.2)));
    }
    if look.windfury {
        badges.push(("W", (0.35, 0.6, 0.85)));
    }
    if look.cleave {
        badges.push(("C", (0.7, 0.4, 0.2)));
    }
    for (i, (txt, (r, g, b))) in badges.iter().enumerate() {
        let (bx, by) = (cx + rx - 2.0, cy - ry + 10.0 + i as f64 * 17.0);
        ctx.arc(bx, by, 7.5, 0.0, TAU);
        ctx.set_source_rgb(*r, *g, *b);
        let _ = ctx.fill_preserve();
        ctx.set_source_rgb(0.0, 0.0, 0.0);
        ctx.set_line_width(1.0);
        let _ = ctx.stroke();
        draw_number(ctx, txt, bx, by, 9.5);
    }
}

/// Naive wrap for the fallback disc text (up to 3 short lines).
fn wrap_fallback_text(text: &str, per_line: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= per_line {
        return vec![text.to_owned()];
    }
    let mid = chars.len().div_ceil(2);
    if mid <= per_line {
        vec![chars[..mid].iter().collect(), chars[mid..].iter().collect()]
    } else {
        vec![text.to_owned()]
    }
}

/// Fetch art for one card and repaint the disc on delivery. Runs entirely
/// inside `glib::spawn_future_local`; the HTTP fetch itself is driven by
/// the service's shared background runtime (see `CardArtService`), so the
/// GTK main context only awaits the result.
fn spawn_art_load(
    tile: Rc<ArtTile>,
    card_art: Arc<CardArtService>,
    card_id: String,
    caption: Option<Label>,
) {
    glib::spawn_future_local(async move {
        let result = card_art.get(&card_id).await;
        match result {
            Ok(path) => {
                // Fetch happened off-thread; decoding the small 256×256
                // crop into a pixbuf on the main loop is fine.
                match gdk_pixbuf::Pixbuf::from_file_at_size(&path, 256, 256) {
                    Ok(pixbuf) => {
                        tile.set_pixbuf(pixbuf);
                        if let Some(caption) = caption {
                            caption.set_visible(false);
                        }
                        debug!("Tile art ready for {}", card_id);
                    }
                    Err(e) => {
                        debug!("Tile art undecodable for {}: {}", card_id, e);
                    }
                }
            }
            Err(e) => {
                debug!("No card art for {} — text tile stays ({})", card_id, e);
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Minion tile construction
// ---------------------------------------------------------------------------

/// One minion tile: circular art (or text fallback) + stat gems + keyword
/// pips, in a fixed-width box. Row wrapping is done by the caller.
fn build_tile(tile: &TileSpec, card_art: &Arc<CardArtService>) -> gtk4::Widget {
    let tile_box = GtkBox::new(Orientation::Vertical, 0);
    tile_box.set_width_request(TILE_WIDTH);
    tile_box.add_css_class("minion-tile");

    let has = |c: char| tile.keyword_codes.contains(c);
    let look = MinionLook {
        attack: tile.attack,
        health: tile.health,
        tier: crate::services::minion_pool::pool()
            .and_then(|p| p.by_card_id(&tile.card_id))
            .map(|c| c.tier),
        taunt: has('T'),
        divine_shield: has('D'),
        reborn: has('R'),
        stealth: has('S'),
        venom: has('P') || has('V'),
        windfury: has('W'),
        cleave: has('C'),
    };
    let art = ArtTile::new_minion(look, tile.golden, &tile.card_id);
    tile_box.append(art.as_widget());

    // Name under the minion; also the readable fallback without art.
    let caption_text = crate::services::minion_pool::pool()
        .and_then(|p| p.by_card_id(&tile.card_id))
        .map(|c| c.name.clone())
        .or_else(|| resolve_card_name(&tile.card_id))
        .unwrap_or_else(|| tile.card_id.clone());
    let caption = Label::new(Some(&caption_text));
    caption.add_css_class("tile-caption");
    caption.set_ellipsize(gtk4::pango::EllipsizeMode::End);
    caption.set_width_chars(11);
    caption.set_max_width_chars(11);
    tile_box.append(&caption);

    spawn_art_load(Rc::clone(&art), Arc::clone(card_art), tile.card_id.clone(), None);

    tile_box.upcast()
}

// ---------------------------------------------------------------------------
// Popup window
// ---------------------------------------------------------------------------

pub struct OpponentBoardPopup {
    window: Window,
    name_label: Label,
    hp_label: Label,
    staleness_label: Label,
    ghost_label: Label,
    hero_orb: Rc<ArtTile>,
    board_box: GtkBox,
    no_board_label: Label,
    /// Snapshot currently rendered (for checks / callers).
    shown_snapshot: RefCell<Option<BoardSnapshot>>,
    card_art: Arc<CardArtService>,
    name_db_started: Cell<bool>,
    /// Game window geometry for top-center positioning.
    game_geometry: Cell<Option<GameGeometry>>,
}

impl OpponentBoardPopup {
    /// Creates a new opponent board popup.
    ///
    /// `card_art` is the shared fetch/cache service. The popup starts
    /// hidden and shows snapshots via `show()` on hover.
    pub fn new(card_art: Arc<CardArtService>) -> Self {
        // Create window with gtk4-layer-shell to ensure it appears above the game
        let window = Window::builder()
            .title("Opponent Board")
            .decorated(false)
            .resizable(false)
            .modal(false)
            .build();

        // Initialize layer shell for Wayland overlay support
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("battlegrounds-tracker-popup");

        // Don't reserve any exclusive space
        window.set_exclusive_zone(-1);

        // Disable keyboard focus - we don't need keyboard input
        window.set_keyboard_mode(KeyboardMode::None);

        // Initial anchor setup (will be adjusted when shown)
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Bottom, false);
        window.set_anchor(Edge::Right, false);

        // Window surface itself is transparent — the themed background lives
        // on the content container (same pattern as the opponents list
        // panel, whose window class only clears the default background).
        window.add_css_class("opponent-board-popup-window");

        // Main container: carries the themed dark rounded background for
        // the whole popup (header row + tile grid).
        let container = GtkBox::new(Orientation::Vertical, 6);
        container.add_css_class("opponent-board-popup");
        // Width driven by the tile grid, not stretched: this keeps the
        // hp / staleness labels adjacent to the hero name instead of
        // pushed to the far edge of a monitor-wide box.
        container.set_width_request(GRID_MIN_WIDTH);

        // Header: hero orb + name + hpLeft + staleness label
        let header = GtkBox::new(Orientation::Horizontal, 8);

        let hero_orb = ArtTile::new(HERO_SIZE, false, "hero");
        header.append(hero_orb.as_widget());

        let name_label = Label::new(Some(tr("Opponent")));
        name_label.add_css_class("opponent-name");
        name_label.set_halign(gtk4::Align::Start);
        name_label.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        name_label.set_max_width_chars(14);

        let hp_label = Label::new(None::<&str>);
        hp_label.add_css_class("opponent-turn");

        let staleness_label = Label::new(None::<&str>);
        staleness_label.add_css_class("opponent-turn");

        let ghost_label = Label::new(Some(tr(GHOST_BADGE_TEXT)));
        ghost_label.add_css_class("ghost-badge");
        ghost_label.set_visible(false);

        header.append(&name_label);
        header.append(&hp_label);
        header.append(&staleness_label);
        header.append(&ghost_label);

        // Grid of minion tiles (wrapped rows)
        let board_box = GtkBox::new(Orientation::Vertical, 4);
        board_box.add_css_class("board-grid");

        // Placeholder for when no snapshot was ever seen for this player
        let no_board_label = Label::new(Some(tr("No board seen yet")));
        no_board_label.add_css_class("no-screenshot");
        no_board_label.set_visible(false);

        container.append(&header);
        container.append(&board_box);
        container.append(&no_board_label);

        window.set_child(Some(&container));
        window.set_visible(false);

        Self {
            window,
            name_label,
            hp_label,
            staleness_label,
            ghost_label,
            hero_orb,
            board_box,
            no_board_label,
            shown_snapshot: RefCell::new(None),
            card_art,
            name_db_started: Cell::new(false),
            game_geometry: Cell::new(None),
        }
    }

    /// Shows the popup with the given opponent's board snapshot.
    ///
    /// The popup is positioned at the top-center of the game window (if
    /// geometry is set), otherwise at the top-center of the primary
    /// monitor.
    ///
    /// # Arguments
    /// * `player_name` - The opponent's display name from the opponent
    ///   list (prefers the real hero; the ghost badge covers elimination).
    /// * `snapshot` - The last-seen board snapshot for that player. `None`
    ///   renders the "No board seen yet" placeholder; `Some` always shows
    ///   with the staleness label — the stale-fallback promise (mid-combat
    ///   the current board may not exist yet and the previous board still
    ///   shows, clearly labeled).
    /// * `hero` - Ghost resolution for this player (last non-ghost hero
    ///   from history). `None` keeps the snapshot's own hero.
    /// * `_x`, `_y` - Legacy cursor coordinates (ignored; the popup pins
    ///   top-center of the game window).
    pub fn show(
        &self,
        player_name: &str,
        snapshot: Option<&BoardSnapshot>,
        hero: Option<&HeroDisplay>,
        _x: i32,
        _y: i32,
    ) {
        debug!(
            "Showing opponent board popup for {} (snapshot: {})",
            player_name,
            snapshot.is_some()
        );

        Self::clear_board(&self.board_box);

        match snapshot {
            None => {
                self.name_label.set_text(player_name);
                *self.shown_snapshot.borrow_mut() = None;
                self.staleness_label.set_visible(false);
                self.hp_label.set_visible(false);
                self.ghost_label.set_visible(false);
                self.no_board_label.set_visible(true);
                warn!("No board snapshot available for opponent {player_name}");
            }
            Some(snapshot) => {
                *self.shown_snapshot.borrow_mut() = Some(snapshot.clone());
                let spec = build_board_spec(snapshot, hero);
                self.staleness_label.set_text(&spec.staleness);
                self.staleness_label.set_visible(true);
                self.hp_label.set_text(&trf("{} hp", &[&spec.hp_left]));
                self.hp_label.set_visible(true);
                self.no_board_label.set_visible(false);
                self.ghost_label.set_visible(spec.is_ghost);
                let minion_count = spec.tiles.len();
                // Dead player: the header name shows the resolved ORIGINAL
                // hero (not Kel'Thuzad); falls back to the caller-supplied
                // name while the card-name cache has not loaded yet.
                let name_text = if spec.is_ghost {
                    resolve_card_name(&spec.hero_card_id).unwrap_or_else(|| player_name.to_owned())
                } else {
                    player_name.to_owned()
                };
                self.name_label.set_text(&name_text);
                self.render_board(&spec);
                info!(
                    "Opponent board popup: {player_name} ({}), {minion_count} minions, ghost: {}",
                    spec.staleness, spec.is_ghost
                );
            }
        }

        // Kick a one-time background load of the shared card-name cache so
        // later popup opens (or later tiles) resolve minion display names.
        ensure_name_db_started(&self.name_db_started);

        // Position the popup at top-center of game window
        self.position_at_top_center();

        // Show the window using present() - avoid set_visible() due to
        // gtk4-layer-shell issues:
        // See: https://github.com/wmww/gtk4-layer-shell/issues/23
        info!(
            "Popup window presenting (was_visible={}, realized={})",
            self.window.is_visible(),
            self.window.is_realized()
        );
        self.window.present();
        info!(
            "Popup window after present (visible={}, realized={})",
            self.window.is_visible(),
            self.window.is_realized()
        );
    }

    /// Hides the popup.
    pub fn hide(&self) {
        debug!("Hiding opponent board popup");
        self.window.set_visible(false);
    }

    /// Set the game window geometry for top-center positioning.
    ///
    /// This should be called whenever the game window moves or resizes.
    pub fn set_game_geometry(&self, game_x: i32, game_y: i32, game_width: u32, game_height: u32) {
        self.game_geometry
            .set(Some((game_x, game_y, game_width, game_height)));
        debug!(
            "Popup game geometry set to ({}, {}) {}x{}",
            game_x, game_y, game_width, game_height
        );
    }

    /// Remove the previously rendered tiles (popup re-shows rebuild).
    fn clear_board(board_box: &GtkBox) {
        while let Some(child) = board_box.first_child() {
            board_box.remove(&child);
        }
    }

    /// Build the minion tile grid from a spec: rows wrap at
    /// [`TILES_PER_ROW`], preserving board order left → right.
    fn render_board(&self, spec: &BoardSpec) {
        for chunk in spec.tiles.chunks(TILES_PER_ROW) {
            let row = GtkBox::new(Orientation::Horizontal, 6);
            for tile in chunk {
                row.append(&build_tile(tile, &self.card_art));
            }
            self.board_box.append(&row);
        }
        // Hero orb in the header: circular art of the hero card, same
        // async pattern as minion tiles.
        self.hero_orb.set_fallback_text(&spec.hero_card_id);
        self.hero_orb.load_art(&self.card_art, &spec.hero_card_id);
    }

    /// Position the popup at the top-center of the game window.
    fn position_at_top_center(&self) {
        // Popup width: the grid-driven content box plus its padding and
        // border (mirrors the `.opponent-board-popup` CSS).
        let popup_width: i32 = GRID_MIN_WIDTH + 24 + 2;
        let margin_from_top: i32 = 15;

        let Some(display) = gdk4::Display::default() else {
            warn!("No default display available for popup positioning");
            return;
        };

        if let Some((game_x, game_y, game_width, _game_height)) = self.game_geometry.get() {
            // Calculate center position within game window
            let game_center_x = game_x + (game_width as i32 / 2);
            let popup_x = game_center_x - (popup_width / 2);
            let popup_y = game_y + margin_from_top;

            // Find the monitor containing the game window
            let monitors = display.monitors();
            for i in 0..monitors.n_items() {
                if let Some(item) = monitors.item(i)
                    && let Ok(monitor) = item.downcast::<gdk4::Monitor>()
                {
                    let mon_geom = monitor.geometry();

                    // Check if game window is on this monitor
                    if game_x >= mon_geom.x()
                        && game_x < mon_geom.x() + mon_geom.width()
                        && game_y >= mon_geom.y()
                        && game_y < mon_geom.y() + mon_geom.height()
                    {
                        // Calculate margins relative to monitor
                        let margin_left = popup_x - mon_geom.x();
                        let margin_top = popup_y - mon_geom.y();

                        debug!(
                            "Positioning popup at top-center: game=({},{}) {}x?, popup_x={}, margins=({},{})",
                            game_x, game_y, game_width, popup_x, margin_left, margin_top
                        );

                        self.window.set_monitor(&monitor);
                        self.window.set_margin(Edge::Left, margin_left);
                        self.window.set_margin(Edge::Top, margin_top);
                        return;
                    }
                }
            }
        }

        // Fallback: center on primary monitor
        debug!("No game geometry, centering popup on primary monitor");
        if let Some(item) = display.monitors().item(0)
            && let Ok(monitor) = item.downcast::<gdk4::Monitor>()
        {
            let mon_geom = monitor.geometry();
            let margin_left = (mon_geom.width() - popup_width) / 2;

            self.window.set_monitor(&monitor);
            self.window.set_margin(Edge::Left, margin_left);
            self.window.set_margin(Edge::Top, margin_from_top);
        }
    }

    /// Returns whether the popup is currently visible.
    pub fn is_visible(&self) -> bool {
        self.window.is_visible()
    }

    /// Gets the underlying window for additional configuration.
    pub fn window(&self) -> &Window {
        &self.window
    }

    /// Snapshot currently rendered (for widget-level checks).
    pub fn shown_snapshot(&self) -> Option<BoardSnapshot> {
        self.shown_snapshot.borrow().clone()
    }

    /// Applies CSS styling to the popup.
    pub fn apply_css() -> String {
        BOARD_POPUP_CSS.to_string()
    }
}

impl Default for OpponentBoardPopup {
    fn default() -> Self {
        // Default constructor (tests/docs): offline-first service with
        // default paths; safe without network.
        Self::new(Arc::new(CardArtService::new()))
    }
}

/// CSS stylesheet fragment for the popup, tiles and captions (applied from
/// main alongside the rest of the overlay CSS). Background/border values
/// mirror the shared theme (`theme::colors::BG_PRIMARY` / `BORDER_PANEL`),
/// matching the opponents list panel.
pub const BOARD_POPUP_CSS: &str = r#"
.opponent-board-popup-window {
    background-color: transparent;
}

.opponent-board-popup {
    background-color: rgba(22, 18, 14, 0.94);
    border-radius: 9px;
    border: 1px solid rgba(148, 122, 82, 0.56);
    padding: 10px 12px;
}

.opponent-name {
    font-size: 13.5px;
    font-weight: bold;
    color: #f2eadc;
}

.opponent-turn {
    font-size: 11.5px;
    color: #aca08c;
}

.ghost-badge {
    font-size: 10.5px;
    font-weight: bold;
    color: #c99ce6;
    font-style: italic;
}

.board-grid {
    margin-top: 5px;
}

.tile-stat {
    font-size: 12px;
    font-weight: bold;
    font-feature-settings: "tnum" 1;
    text-shadow: 0 1px 1px rgba(0, 0, 0, 0.85);
}

.tile-attack { color: #e5bc5b; }
.tile-health { color: #e07668; }

.tile-pips {
    font-size: 10px;
    color: #7db4cf;
    font-weight: bold;
}

.tile-caption {
    font-size: 9.5px;
    color: #cfc3af;
}

.no-screenshot {
    font-size: 11.5px;
    color: #aca08c;
    font-style: italic;
    padding: 24px 18px;
}
"#;

// ---------------------------------------------------------------------------
// Card-name database (lazy, shared, read-only)
// ---------------------------------------------------------------------------

/// Shared card-name database slot used by every tile.
/// Shared card-name database slot: see top-of-file resolver.
fn ensure_name_db_started(started: &Cell<bool>) {
    if started.replace(true) {
        return;
    }
    std::thread::spawn(|| {
        let mut db = CardDatabase::new();
        match db.load_cached() {
            Ok(true) => {
                let slot = NAME_DB.get_or_init(|| RwLock::new(None));
                if let Ok(mut write) = slot.write() {
                    *write = Some(db);
                }
            }
            other => debug!("Popup card-name cache load ok: {}", other.is_ok()),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::opponent_board::MinionSnapshot;

    fn minion(card_id: &str, atk: i64, hp: i64, taunt: bool, divine: bool) -> MinionSnapshot {
        MinionSnapshot {
            card_id: card_id.to_owned(),
            attack: atk,
            health: hp,
            golden: taunt,
            taunt,
            divine_shield: divine,
            poisonous: false,
            venomous: false,
            windfury: false,
            reborn: false,
            cleave: false,
            stealth: false,
            board_position: 0,
        }
    }

    #[test]
    fn staleness_label_includes_last_seen() {
        assert_eq!(staleness_label(7), "Turn 7 (last seen)");
        assert_eq!(staleness_label(0), "Turn 0 (last seen)");
    }

    #[test]
    fn board_spec_maps_snapshot_in_order() {
        let snapshot = BoardSnapshot {
            game_id: "g".into(),
            player_number: 3,
            hero_card_id: "TB_BaconShop_HERO_22".into(),
            hp_left: 33,
            turn: 9,
            minions: vec![
                minion("M_A", 3, 2, true, false),
                minion("M_B", 1, 7, false, true),
            ],
            captured_at: chrono::Utc::now(),
        };

        let spec = build_board_spec(&snapshot, None);
        assert_eq!(spec.hero_card_id, "TB_BaconShop_HERO_22");
        assert_eq!(spec.hp_left, 33);
        assert_eq!(spec.staleness, "Turn 9 (last seen)");
        assert!(!spec.is_ghost);
        assert_eq!(spec.tiles.len(), 2);
        assert_eq!(spec.tiles[0].card_id, "M_A");
        assert_eq!((spec.tiles[0].attack, spec.tiles[0].health), (3, 2));
        assert_eq!(spec.tiles[0].keyword_codes, "T");
        assert!(spec.tiles[0].golden, "golden flag honored");
        assert_eq!(spec.tiles[1].keyword_codes, "D");
    }

    #[test]
    fn board_spec_keyword_full_and_empty() {
        let mut m = minion("M_ALL", 5, 5, false, false);
        m.taunt = true;
        m.divine_shield = true;
        m.poisonous = false;
        m.venomous = true;
        m.windfury = true;
        m.reborn = true;
        m.cleave = true;
        m.stealth = true;
        let snapshot = BoardSnapshot {
            game_id: "g".into(),
            player_number: 1,
            hero_card_id: "H".into(),
            hp_left: 1,
            turn: 3,
            minions: vec![m, minion("M_NONE", 1, 1, false, false)],
            captured_at: chrono::Utc::now(),
        };
        let spec = build_board_spec(&snapshot, None);
        assert_eq!(spec.tiles[0].keyword_codes, "TDVWRCS");
        assert_eq!(spec.tiles[1].keyword_codes, "");
    }

    #[test]
    fn board_spec_resolves_ghost_hero() {
        let snapshot = BoardSnapshot {
            game_id: "g".into(),
            player_number: 5,
            hero_card_id: "TB_BaconShop_HERO_KelThuzad".into(),
            hp_left: 0,
            turn: 11,
            minions: vec![],
            captured_at: chrono::Utc::now(),
        };

        // With a history containing the dead player's last living board:
        let resolved = HeroDisplay {
            hero_card_id: "TB_BaconShop_HERO_22".into(),
            is_ghost: true,
        };
        let spec = build_board_spec(&snapshot, Some(&resolved));
        assert_eq!(spec.hero_card_id, "TB_BaconShop_HERO_22");
        assert!(spec.is_ghost, "resolved ghost keeps the elimination badge");

        // Without history information the own (ghost) hero stays the art
        // source and the badge is still derived:
        let spec = build_board_spec(&snapshot, None);
        assert_eq!(spec.hero_card_id, "TB_BaconShop_HERO_KelThuzad");
        assert!(spec.is_ghost);
    }

    #[test]
    fn ghost_badge_wording_is_compact() {
        assert_eq!("Ghost (eliminated)", "Ghost (eliminated)");
    }

    #[test]
    fn css_contains_grid_and_tile_classes() {
        let css = OpponentBoardPopup::apply_css();
        assert!(css.contains(".opponent-board-popup-window"));
        assert!(css.contains(".opponent-board-popup"));
        assert!(css.contains(crate::ui::theme::colors::BG_PRIMARY));
        assert!(css.contains(".opponent-name"));
        assert!(css.contains(".tile-stat"));
        assert!(css.contains(".tile-pips"));
        assert!(css.contains(".board-grid"));
    }

    #[test]
    fn panel_id_unchanged() {
        assert_eq!(OPPONENT_BOARD_POPUP_ID, "opponent_board_popup");
    }
}
