//! User layout: where you dragged each panel, and the UI size.
//!
//! Saved to `~/bglnx-tracker/layout.json`. Offsets are per panel (keyed by
//! the panel's layer namespace, e.g. `battlegrounds-tracker-counters`) and
//! stored in 1080p units, so a panel moved on a 4K game stays in the same
//! spot relative to the game at any resolution.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

/// Bumped whenever any persisted user setting changes so live panels refresh immediately.
pub static LAYOUT_REV: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UserLayout {
    /// UI size: `None` = automatic (2x on 2160p+ monitors), else 1 or 2.
    #[serde(default)]
    pub ui_scale: Option<i32>,
    /// Per-panel offset (dx, dy) in 1080p units.
    #[serde(default)]
    pub offsets: HashMap<String, (f64, f64)>,
    /// The minion list bar is switched off.
    #[serde(default)]
    pub hide_minions: bool,
    /// Opponents' ratings are switched off.
    #[serde(default)]
    pub hide_ratings: bool,
    /// Legacy field kept for backwards compatibility; use `show_bg_counters` (default OFF).
    #[serde(default)]
    pub hide_bg_counters: bool,
    /// Battlegrounds top-left counters strip is opted-in (default OFF).
    #[serde(default)]
    pub show_bg_counters: bool,
    /// Show optional extra BG keywords (legacy; superseded by per-keyword `bg_keywords`).
    #[serde(default)]
    pub show_extra_keywords: bool,
    /// Per-keyword visibility overrides in the BG keywords bar (keyed by `Keyword::short()`).
    #[serde(default)]
    pub bg_keywords: HashMap<String, bool>,
    /// Keep the BG Session overlay visible inside Battlegrounds matches too (default OFF: lobby only).
    #[serde(default)]
    pub bg_session_in_game: bool,
    /// Show the BG Hero Guide overlay window (toggled from Hub).
    #[serde(default)]
    pub bg_hero_guide_visible: bool,
    /// Disable automatic Hero Picker Helper popup during Battlegrounds hero selection.
    #[serde(default)]
    pub hide_bg_hero_picker: bool,
    /// Disable automatic Timewarped Tavern card stats overlay.
    #[serde(default)]
    pub hide_bg_timewarped: bool,
    /// Preferred MMR bracket for the BG Hero Picker Helper ("all", "top25", "top10", "top1").
    #[serde(default)]
    pub bg_hero_mmr_bracket: String,
    /// Constructed LETHAL! popup pill is switched off.
    #[serde(default)]
    pub hide_lethal_alert: bool,
    /// Constructed Player Deck panel hidden.
    #[serde(default)]
    pub hide_std_deck: bool,
    /// Constructed Opponent panel hidden.
    #[serde(default)]
    pub hide_std_opp: bool,
    /// Constructed Counters strip hidden.
    #[serde(default)]
    pub hide_std_counters: bool,
    /// Constructed Stats / Match History panel visible in-game.
    #[serde(default)]
    pub show_std_stats: bool,
    /// Disable pre-game deck & winrate preview on the Standard deck-selection screen.
    #[serde(default)]
    pub hide_std_deck_preview: bool,
    /// Disable the in-game HSMonk mulligan winrate badges shown above offered opening cards.
    #[serde(default)]
    pub hide_std_mulligan: bool,
    /// Disable the Arena Draft Card & Hero Picker overlay.
    #[serde(default)]
    pub hide_arena_picker: bool,
    /// Disable strict deck synergy badges & hover popup on Arena Draft cards.
    #[serde(default)]
    pub hide_arena_synergy: bool,
    /// Disable the Underground Arena Redraft Cut-5 lowest-winrate panel.
    #[serde(default)]
    pub hide_arena_redraft_cut: bool,
    /// Show text abbreviations instead of tribe icons in the BG tribes bar.
    #[serde(default)]
    pub tribe_text_labels: bool,
    /// Hide drawn (`remaining == 0`) cards from the Constructed decklist instead of fading them in place.
    #[serde(default)]
    pub hide_drawn_cards: bool,
    /// Global overlay opacity (`0.40..=1.0`, default `1.0`).
    #[serde(default)]
    pub overlay_opacity: Option<f64>,
    /// Panels can't be dragged or resized in-game (default OFF).
    #[serde(default)]
    pub lock_panels: bool,
    /// Interface language: `None` = automatic, else "en" or "fr".
    #[serde(default)]
    pub language: Option<String>,
    /// Per-panel size factor (1.0 = normal), keyed like `offsets`.
    #[serde(default)]
    pub zoom: HashMap<String, f64>,
}

fn path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let dir = PathBuf::from(home).join("bglnx-tracker");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("layout.json"))
}

static LAYOUT: Mutex<Option<UserLayout>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut UserLayout) -> R) -> R {
    let mut g = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        let loaded = path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        *g = Some(loaded);
    }
    f(g.as_mut().expect("loaded above"))
}

/// Writes the layout to disk and notifies live panels via `LAYOUT_REV`.
pub fn save() {
    LAYOUT_REV.fetch_add(1, Ordering::Relaxed);
    let json = with(|l| serde_json::to_string_pretty(l));
    match (path(), json) {
        (Some(p), Ok(j)) => {
            if let Err(e) = std::fs::write(&p, j) {
                warn!("Layout: could not save {}: {}", p.display(), e);
            }
        }
        _ => warn!("Layout: could not save"),
    }
}

/// Monotonic revision bumped on every layout/settings save.
pub fn rev() -> u64 {
    LAYOUT_REV.load(Ordering::Relaxed)
}

/// A panel's offset in 1080p units.
pub fn offset(name: &str) -> (f64, f64) {
    with(|l| l.offsets.get(name).copied().unwrap_or((0.0, 0.0)))
}

/// Sets a panel's offset (not saved until [`save`]).
pub fn set_offset(name: &str, dx: f64, dy: f64) {
    with(|l| {
        l.offsets.insert(name.to_string(), (dx, dy));
    });
}

/// A panel's size factor (1.0 = normal).
pub fn zoom(name: &str) -> f64 {
    with(|l| l.zoom.get(name).copied().unwrap_or(1.0))
}

/// Sets a panel's size factor (not saved until [`save`]).
pub fn set_zoom(name: &str, z: f64) {
    with(|l| {
        if (z - 1.0).abs() < 0.01 {
            l.zoom.remove(name);
        } else {
            l.zoom.insert(name.to_string(), z);
        }
    });
}

/// Forgets all moved positions and panel sizes.
pub fn reset_offsets() {
    with(|l| {
        l.offsets.clear();
        l.zoom.clear();
    });
    save();
    info!("Layout: panel positions reset");
}

/// The stored UI size choice (`None` = automatic).
pub fn ui_scale_choice() -> Option<i32> {
    with(|l| l.ui_scale)
}

/// Stores the UI size choice and saves.
pub fn set_ui_scale_choice(scale: Option<i32>) {
    with(|l| l.ui_scale = scale);
    save();
}

/// Whether the minion list bar is switched off.
pub fn minions_hidden() -> bool {
    with(|l| l.hide_minions)
}

/// Switches the minion list bar on or off (saved).
pub fn set_minions_hidden(hidden: bool) {
    with(|l| l.hide_minions = hidden);
    save();
}

/// Whether opponents' ratings are switched off.
pub fn ratings_hidden() -> bool {
    with(|l| l.hide_ratings)
}

/// Switches opponents' ratings off or on (saved).
pub fn set_ratings_hidden(hidden: bool) {
    with(|l| l.hide_ratings = hidden);
    save();
}

/// Whether the Battlegrounds top-left counters strip is switched off (default: hidden/off).
pub fn bg_counters_hidden() -> bool {
    with(|l| !l.show_bg_counters)
}

/// Switches the Battlegrounds counters strip off or on (saved).
pub fn set_bg_counters_hidden(hidden: bool) {
    with(|l| {
        l.show_bg_counters = !hidden;
        l.hide_bg_counters = hidden;
    });
    save();
}

/// Whether optional extra BG keywords are shown (legacy helper).
pub fn show_extra_keywords() -> bool {
    with(|l| l.show_extra_keywords)
}

/// Switches optional extra BG keywords on or off (legacy helper).
pub fn set_show_extra_keywords(show: bool) {
    with(|l| l.show_extra_keywords = show);
    save();
}

/// Whether an individual BG keyword filter button is enabled in the minion bar.
pub fn bg_keyword_enabled(short: &str, default_on: bool) -> bool {
    with(|l| {
        if let Some(&v) = l.bg_keywords.get(short) {
            v
        } else if !default_on && l.show_extra_keywords {
            true
        } else {
            default_on
        }
    })
}

/// Enable or disable an individual BG keyword filter button (saved).
pub fn set_bg_keyword_enabled(short: &str, enabled: bool) {
    with(|l| {
        l.bg_keywords.insert(short.to_string(), enabled);
    });
    save();
}

/// Whether panels are protected from being dragged or resized in-game (default OFF).
pub fn panels_locked() -> bool {
    with(|l| l.lock_panels)
}

pub fn set_panels_locked(locked: bool) {
    with(|l| l.lock_panels = locked);
    save();
}

pub fn language() -> Option<String> {
    with(|l| l.language.clone())
}

/// Takes effect on the next launch.
pub fn set_language(code: Option<&str>) {
    with(|l| l.language = code.map(str::to_owned));
    save();
}

/// Whether the BG Session panel should also remain visible inside BG games (default OFF).
pub fn bg_session_in_game() -> bool {
    with(|l| l.bg_session_in_game)
}

pub fn set_bg_session_in_game(show: bool) {
    with(|l| l.bg_session_in_game = show);
    save();
}

/// Whether the BG Hero Guide panel is toggled on from the Hub (default OFF).
pub fn bg_hero_guide_visible() -> bool {
    with(|l| l.bg_hero_guide_visible)
}

pub fn set_bg_hero_guide_visible(show: bool) {
    with(|l| l.bg_hero_guide_visible = show);
    save();
}

/// Whether the BG Hero Picker Helper auto-shows during Hero Selection (default ON).
pub fn bg_hero_picker_auto() -> bool {
    with(|l| !l.hide_bg_hero_picker)
}

pub fn set_bg_hero_picker_auto(enabled: bool) {
    with(|l| l.hide_bg_hero_picker = !enabled);
    save();
}

/// Whether the BG Timewarped Tavern stats overlay is enabled (default ON).
pub fn bg_timewarped_visible() -> bool {
    with(|l| !l.hide_bg_timewarped)
}

pub fn set_bg_timewarped_visible(enabled: bool) {
    with(|l| l.hide_bg_timewarped = !enabled);
    save();
}

/// Preferred MMR bracket for BG Hero Picker Helper stats (default All MMR).
pub fn bg_hero_mmr_bracket() -> crate::services::bg_hero_stats::MmrBracket {
    with(|l| crate::services::bg_hero_stats::MmrBracket::from_key(&l.bg_hero_mmr_bracket))
}

pub fn set_bg_hero_mmr_bracket(bracket: crate::services::bg_hero_stats::MmrBracket) {
    with(|l| l.bg_hero_mmr_bracket = bracket.key().to_string());
    save();
}

/// Whether the Constructed LETHAL! popup pill is switched off.
pub fn lethal_alert_hidden() -> bool {
    with(|l| l.hide_lethal_alert)
}

/// Switches the Constructed LETHAL! popup pill off or on (saved).
pub fn set_lethal_alert_hidden(hidden: bool) {
    with(|l| l.hide_lethal_alert = hidden);
    save();
}

/// Constructed Player Deck panel visibility (default: shown).
pub fn std_deck_visible() -> bool {
    with(|l| !l.hide_std_deck)
}

pub fn set_std_deck_visible(visible: bool) {
    with(|l| l.hide_std_deck = !visible);
    save();
}

/// Constructed Opponent panel visibility (default: shown).
pub fn std_opp_visible() -> bool {
    with(|l| !l.hide_std_opp)
}

pub fn set_std_opp_visible(visible: bool) {
    with(|l| l.hide_std_opp = !visible);
    save();
}

/// Constructed Counters strip visibility (default: shown).
pub fn std_counters_visible() -> bool {
    with(|l| !l.hide_std_counters)
}

pub fn set_std_counters_visible(visible: bool) {
    with(|l| l.hide_std_counters = !visible);
    save();
}

/// Constructed in-game Stats / Match History panel visibility (default: hidden).
pub fn std_stats_visible() -> bool {
    with(|l| l.show_std_stats)
}

pub fn set_std_stats_visible(visible: bool) {
    with(|l| l.show_std_stats = visible);
    save();
}

/// Pre-game deck & winrate preview on the Standard Play deck-picker screen (default: shown).
pub fn std_deck_preview_visible() -> bool {
    with(|l| !l.hide_std_deck_preview)
}

pub fn set_std_deck_preview_visible(visible: bool) {
    with(|l| l.hide_std_deck_preview = !visible);
    save();
}

/// In-game HSMonk mulligan winrate overlay above opening-hand cards (default: shown).
pub fn std_mulligan_visible() -> bool {
    with(|l| !l.hide_std_mulligan)
}

pub fn set_std_mulligan_visible(visible: bool) {
    with(|l| l.hide_std_mulligan = !visible);
    save();
}

/// Floating Arena Draft Card & Hero Picker overlay (default: shown).
pub fn arena_picker_visible() -> bool {
    with(|l| !l.hide_arena_picker)
}

pub fn set_arena_picker_visible(visible: bool) {
    with(|l| l.hide_arena_picker = !visible);
    save();
}

/// Strict deck synergy indicator badges & hover popup in Arena Draft (default: shown).
pub fn arena_synergy_visible() -> bool {
    with(|l| !l.hide_arena_synergy)
}

pub fn set_arena_synergy_visible(visible: bool) {
    with(|l| l.hide_arena_synergy = !visible);
    save();
}

/// Underground Arena Redraft Cut-5 lowest-WR panel (default: shown).
pub fn arena_redraft_cut_visible() -> bool {
    with(|l| !l.hide_arena_redraft_cut)
}

pub fn set_arena_redraft_cut_visible(visible: bool) {
    with(|l| l.hide_arena_redraft_cut = !visible);
    save();
}

/// Whether the BG tribes bar uses text labels instead of tribe symbols.
pub fn tribe_text_labels() -> bool {
    with(|l| l.tribe_text_labels)
}

/// Switches BG tribes bar between symbols (`false`) and text labels (`true`) (saved).
pub fn set_tribe_text_labels(use_text: bool) {
    with(|l| l.tribe_text_labels = use_text);
    save();
}

/// Whether drawn (`remaining == 0`) cards stay dimmed in place in the Constructed decklist (default ON).
pub fn std_fade_drawn_cards() -> bool {
    with(|l| !l.hide_drawn_cards)
}

pub fn set_std_fade_drawn_cards(fade: bool) {
    with(|l| l.hide_drawn_cards = !fade);
    save();
}

/// Global opacity factor applied to in-game overlay panels (`0.40..=1.0`, default `1.0`).
pub fn overlay_opacity() -> f64 {
    with(|l| l.overlay_opacity.unwrap_or(1.0).clamp(0.40, 1.0))
}

pub fn set_overlay_opacity(opacity: f64) {
    let clamped = opacity.clamp(0.40, 1.0);
    with(|l| l.overlay_opacity = Some((clamped * 100.0).round() / 100.0));
    save();
}
