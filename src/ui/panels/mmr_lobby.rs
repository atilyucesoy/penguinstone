//! "Lobby MMR" panel: every opponent you've hovered this game, with name,
//! rating and leaderboard rank, best first. Fills in as you hover and
//! starts over when a new game begins.

use crate::i18n::{tr, trf};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use crate::services::leaderboard::ocr_fold;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, CssProvider, Label, Orientation, Window};

use crate::services::mmr::{format_rating, LobbyRow, MmrEvent, GAME_END_GENERATION, GAME_GENERATION};
use crate::services::x11_geometry::WindowGeometry;
use crate::ui::layer::{Edge, KeyboardMode, Layer, OverlayLayer};

/// Gap to the game window's right edge and top, at 1080p (scaled).
const RIGHT_GAP_1080: f64 = 12.0;
const TOP_GAP_1080: f64 = 400.0;
/// Players in a Battlegrounds lobby (you plus seven opponents).
const LOBBY_SIZE: usize = 8;

/// The lobby panel.
pub struct MmrLobbyPanel {
    window: Window,
    list: GtkBox,
    header: Label,
    rows: Rc<RefCell<Vec<Player>>>,
    generation: Rc<Cell<u64>>,
    end_generation: Rc<Cell<u64>>,
}

impl MmrLobbyPanel {
    pub fn new() -> Rc<Self> {
        let window = Window::builder()
            .title("Battlegrounds Lobby MMR")
            .decorated(false)
            .resizable(false)
            .build();
        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_namespace("battlegrounds-tracker-mmr-lobby");
        window.set_exclusive_zone(-1);
        window.set_keyboard_mode(KeyboardMode::None);
        window.set_anchor(Edge::Top, true);
        window.set_anchor(Edge::Right, true);
        window.set_anchor(Edge::Bottom, false);
        window.set_anchor(Edge::Left, false);
        window.add_css_class("mmr-lobby-window");

        let outer = GtkBox::new(Orientation::Vertical, 4);
        outer.add_css_class("mmr-lobby");
        let header = Label::new(Some(tr("Lobby MMR")));
        header.add_css_class("mmr-lobby-header");
        header.set_xalign(0.0);
        outer.append(&header);
        let list = GtkBox::new(Orientation::Vertical, 2);
        outer.append(&list);
        window.set_child(Some(&outer));

        let css = CssProvider::new();
        css.load_from_string(
            r#"
            window.mmr-lobby-window { background-color: transparent; }
            .mmr-lobby {
                padding: 10px 14px;
                background-color: rgba(22, 18, 14, 0.94);
                border: 1px solid rgba(148, 122, 82, 0.56);
                border-radius: 9px;
            }
            .mmr-lobby-header { font-size: 11.5pt; font-weight: bold; color: #e5bc5b; margin-bottom: 4px; }
            .mmr-lobby-name { font-size: 11pt; color: #f2eadc; }
            .mmr-lobby-rating { font-size: 11pt; font-weight: bold; color: #e5bc5b; font-feature-settings: "tnum" 1; }
            .mmr-lobby-rank { font-size: 9.5pt; color: #aca08c; font-feature-settings: "tnum" 1; }
            .mmr-lobby-unrated { font-size: 10.5pt; color: #aca08c; }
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
            list,
            header,
            rows: Rc::new(RefCell::new(Vec::new())),
            generation: Rc::new(Cell::new(GAME_GENERATION.load(Ordering::Relaxed))),
            end_generation: Rc::new(Cell::new(GAME_END_GENERATION.load(Ordering::Relaxed))),
        });

        // Clear as soon as a new game starts, even before the next hover.
        let weak = Rc::downgrade(&panel);
        glib::timeout_add_local(Duration::from_secs(1), move || match weak.upgrade() {
            Some(p) => {
                p.check_new_game();
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });
        panel
    }

    fn check_new_game(&self) {
        if crate::services::mmr::MENU_VISIBLE.load(Ordering::Relaxed)
            || crate::ui::constructed_overlay::is_constructed_active()
        {
            self.window.set_visible(false);
        }
        // Ratings sit next to the portraits when the game's memory is
        // readable; this box is only the fallback.
        if crate::services::mmr::PLAYER_RATINGS.lock().is_ok_and(|r| !r.is_empty())
            || crate::ui::user_layout::ratings_hidden()
        {
            self.window.set_visible(false);
        }
        let now = GAME_GENERATION.load(Ordering::Relaxed);
        if now != self.generation.get() {
            self.generation.set(now);
            self.end_generation.set(GAME_END_GENERATION.load(Ordering::Relaxed));
            self.rows.borrow_mut().clear();
            self.window.set_visible(false);
        }
    }

    /// Applies an event from the MMR service.
    pub fn handle(&self, ev: &MmrEvent) {
        self.check_new_game();
        if crate::ui::constructed_overlay::is_constructed_active() {
            return;
        }
        let MmrEvent::Show { row: Some(row), game, .. } = ev else {
            return;
        };
        {
            let mut rows = self.rows.borrow_mut();
            // The previous game ended since the last read: this is a new lobby.
            let ended = GAME_END_GENERATION.load(Ordering::Relaxed);
            if ended != self.end_generation.get() {
                self.end_generation.set(ended);
                rows.clear();
            }
            add_reading(&mut rows, row);
        }
        self.rebuild();
        self.place(game);
        // Let the window take the new content's size (it doesn't shrink or
        // grow on its own once mapped).
        self.window.set_visible(false);
        self.window.set_default_size(1, 1);
        self.window.set_visible(true);
    }

    fn rebuild(&self) {
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        let rows = self.rows.borrow();
        let shown: Vec<LobbyRow> = rows.iter().map(Player::row).collect();
        let mut sorted: Vec<&LobbyRow> = shown.iter().collect();
        sorted.sort_by(|a, b| {
            b.rating
                .cmp(&a.rating)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let rated = sorted.iter().filter(|r| r.rating.is_some()).count();
        self.header.set_text(&trf(
            "Lobby MMR · {} read · {} at 8,000+",
            &[&sorted.len(), &rated],
        ));
        for r in sorted {
            let line = GtkBox::new(Orientation::Horizontal, 10);
            let name = Label::new(Some(&r.name));
            name.add_css_class("mmr-lobby-name");
            name.set_xalign(0.0);
            name.set_hexpand(true);
            line.append(&name);
            match (r.rating, &r.region, r.rank) {
                (Some(rating), region, rank) => {
                    let v = Label::new(Some(&format_rating(rating)));
                    v.add_css_class("mmr-lobby-rating");
                    line.append(&v);
                    let rk = Label::new(Some(&format!(
                        "{} #{}",
                        region.as_deref().unwrap_or(""),
                        rank.map(|n| n.to_string()).unwrap_or_default()
                    )));
                    rk.add_css_class("mmr-lobby-rank");
                    line.append(&rk);
                }
                _ => {
                    let v = Label::new(Some(tr("under 8,000")));
                    v.add_css_class("mmr-lobby-unrated");
                    line.append(&v);
                }
            }
            self.list.append(&line);
        }
    }

    /// Right edge of the game window, below the composition guides panel.
    fn place(&self, game: &WindowGeometry) {
        let display = WidgetExt::display(&self.window);
        let monitors = display.monitors();
        let cx = game.x + game.width as i32 / 2;
        let cy = game.y + game.height as i32 / 2;
        let mut chosen: Option<gdk::Monitor> = None;
        for i in 0..monitors.n_items() {
            if let Some(m) = monitors.item(i).and_then(|o| o.downcast::<gdk::Monitor>().ok()) {
                let g = m.geometry();
                let s = m.scale_factor().max(1);
                if cx >= g.x() * s && cx < (g.x() + g.width()) * s && cy >= g.y() * s && cy < (g.y() + g.height()) * s {
                    chosen = Some(m);
                    break;
                }
            }
        }
        let Some(m) = chosen else { return };
        let g = m.geometry();
        let s = m.scale_factor().max(1);
        let k = game.height as f64 / 1080.0;
        let game_right = (game.x + game.width as i32) / s;
        let right = (g.x() + g.width() - game_right) + (RIGHT_GAP_1080 * k) as i32 / s;
        let top = (game.y / s - g.y()) + (TOP_GAP_1080 * k) as i32 / s;
        self.window.set_monitor(&m);
        self.window.set_margin(Edge::Right, right.max(0));
        self.window.set_margin(Edge::Top, top.max(0));
    }
}

/// Adds one tooltip reading to the lobby. A lobby has at most 8 players,
/// so an overflow means a one-off misread: drop the unrated entry read the
/// fewest times (oldest first).
fn add_reading(rows: &mut Vec<Player>, row: &LobbyRow) {
    match rows.iter_mut().find(|p| p.matches(row)) {
        Some(p) => p.add(row),
        None => rows.push(Player::new(row)),
    }
    while rows.len() > LOBBY_SIZE {
        let weakest = rows
            .iter()
            .enumerate()
            .filter(|(_, p)| p.rated.is_none())
            .min_by_key(|(i, p)| (p.reads(), *i))
            .map(|(i, _)| i)
            .unwrap_or(0);
        rows.remove(weakest);
    }
}

/// One lobby player, possibly read with slightly different spellings on
/// different hovers (OCR). Shows the spelling read most often; a
/// leaderboard match always wins.
struct Player {
    spellings: HashMap<String, u32>,
    latest: LobbyRow,
    rated: Option<LobbyRow>,
}

impl Player {
    fn new(row: &LobbyRow) -> Self {
        let mut p = Self { spellings: HashMap::new(), latest: row.clone(), rated: None };
        p.add(row);
        p
    }

    fn add(&mut self, row: &LobbyRow) {
        *self.spellings.entry(row.name.clone()).or_insert(0) += 1;
        self.latest = row.clone();
        if row.rating.is_some() {
            self.rated = Some(row.clone());
        }
    }

    fn reads(&self) -> u32 {
        self.spellings.values().sum()
    }

    fn matches(&self, row: &LobbyRow) -> bool {
        if let (Some(a), Some(_)) = (&self.rated, row.rating) {
            return a.name.eq_ignore_ascii_case(&row.name);
        }
        self.spellings.keys().any(|k| same_player(k, &row.name))
    }

    fn row(&self) -> LobbyRow {
        if let Some(r) = &self.rated {
            return r.clone();
        }
        let best = self
            .spellings
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then_with(|| a.0.chars().count().cmp(&b.0.chars().count())))
            .map(|(n, _)| n.clone())
            .unwrap_or_else(|| self.latest.name.clone());
        LobbyRow { name: best, ..self.latest.clone() }
    }
}

/// Folds Cyrillic letters that look like Latin ones (and OCR's usual
/// confusions) so "ВИН" and "BUH" compare equal.
fn look_alike_fold(name: &str) -> String {
    let lowered: String = name
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'в' => 'b',
            'и' | 'й' | 'ц' => 'u',
            'н' => 'h',
            'к' => 'k',
            'м' => 'm',
            'т' => 't',
            'г' => 'r',
            'п' => 'n',
            'ь' | 'ъ' => 'b',
            'з' => '3',
            'ч' => '4',
            other => other,
        })
        .collect();
    ocr_fold(&lowered)
}

/// Levenshtein distance, capped (returns `cap + 1` once exceeded).
fn edit_distance(a: &str, b: &str, cap: usize) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > cap {
        return cap + 1;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(ca != cb)).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        if cur.iter().min().copied().unwrap_or(0) > cap {
            return cap + 1;
        }
        prev = cur;
    }
    prev[b.len()]
}

/// True when two OCR readings are probably the same player name.
fn same_player(a: &str, b: &str) -> bool {
    let (fa, fb) = (look_alike_fold(a), look_alike_fold(b));
    if fa.is_empty() || fb.is_empty() {
        return false;
    }
    if fa == fb {
        return true;
    }
    let len = fa.chars().count().min(fb.chars().count());
    let cap = if len >= 8 { 2 } else if len >= 4 { 1 } else { 0 };
    edit_distance(&fa, &fb, cap) <= cap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn misreads_from_roman_log_match() {
        // Pairs read for the same players in one lobby (tracker.log 2026-12-06).
        for (a, b) in [
            ("Riemse", "Rlemse"),
            ("ВИН", "BUH"),
            ("хитрыистраус", "ХитрыйСтраус"),
            ("Maxence21War", "Maxence21Wa"),
            ("Schokobon", "Schokobon"),
        ] {
            assert!(same_player(a, b), "{a} vs {b}");
        }
    }

    #[test]
    fn different_players_stay_apart() {
        for (a, b) in [
            ("micri", "Luxxn"),
            ("HellKaiser", "Schokobon"),
            ("DIFANTOS", "satanClaws"),
            ("NORE", "меп"),
            ("BananaKing", "spaux"),
        ] {
            assert!(!same_player(a, b), "{a} vs {b}");
        }
    }

    fn row(name: &str, rating: Option<u32>) -> LobbyRow {
        LobbyRow { name: name.into(), rating, region: rating.map(|_| "EU".into()), rank: rating.map(|_| 1) }
    }

    /// Every reading from one real lobby (Roman's tracker.log, 16:11-16:34).
    #[test]
    fn real_lobby_settles_on_eight() {
        let reads = [
            ("micri", None), ("ВИН", None), ("scnoRobpon", None), ("Maxence21War", None),
            ("Riemse", None), ("Luxxn", None), ("HellKaiser", Some(8734)), ("хитрыистраус", None),
            ("Schokobon", Some(8466)), ("Schokobon", Some(8466)), ("Rlemse", None),
            ("Schokobon", Some(8466)), ("Rlemse", None), ("HellKaiser", Some(8734)),
            ("ХитрыйСтраус", None), ("micri", None), ("BUH", None), ("Maxence21Wa", None),
            ("Maxence21Wa", None), ("Luxxn", None),
        ];
        let mut rows = Vec::new();
        for (n, r) in reads {
            add_reading(&mut rows, &row(n, r));
        }
        let mut names: Vec<String> = rows.iter().map(|p| p.row().name).collect();
        names.sort();
        assert_eq!(rows.len(), 8, "{names:?}");
        for must in ["HellKaiser", "Schokobon", "micri", "Luxxn"] {
            assert!(names.iter().any(|n| n == must), "{must} missing from {names:?}");
        }
        assert!(!names.iter().any(|n| n == "scnoRobpon"), "{names:?}");
    }

    #[test]
    fn most_read_spelling_wins() {
        let mut p = Player::new(&row("Rlemse", None));
        p.add(&row("Riemse", None));
        p.add(&row("Riemse", None));
        assert_eq!(p.row().name, "Riemse");
    }

    #[test]
    fn rated_reading_wins() {
        let mut p = Player::new(&row("HeIlKaiser", None));
        assert!(p.matches(&row("HellKaiser", Some(8734))));
        p.add(&row("HellKaiser", Some(8734)));
        assert_eq!(p.row().rating, Some(8734));
    }
}
