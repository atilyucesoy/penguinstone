//! User layout: where you dragged each panel, and the UI size.
//!
//! Saved to `~/bglnx-tracker/layout.json`. Offsets are per panel (keyed by
//! the panel's layer namespace, e.g. `battlegrounds-tracker-counters`) and
//! stored in 1080p units, so a panel moved on a 4K game stays in the same
//! spot relative to the game at any resolution.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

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
    /// Battlegrounds spell/minion counters strip is switched off.
    #[serde(default)]
    pub hide_bg_counters: bool,
    /// Constructed LETHAL! popup pill is switched off.
    #[serde(default)]
    pub hide_lethal_alert: bool,
    /// Show text abbreviations instead of tribe icons in the BG tribes bar.
    #[serde(default)]
    pub tribe_text_labels: bool,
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

/// Writes the layout to disk.
pub fn save() {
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

/// Whether the Battlegrounds counters strip is switched off.
pub fn bg_counters_hidden() -> bool {
    with(|l| l.hide_bg_counters)
}

/// Switches the Battlegrounds counters strip off or on (saved).
pub fn set_bg_counters_hidden(hidden: bool) {
    with(|l| l.hide_bg_counters = hidden);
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

/// Whether the BG tribes bar uses text labels instead of tribe symbols.
pub fn tribe_text_labels() -> bool {
    with(|l| l.tribe_text_labels)
}

/// Switches BG tribes bar between symbols (`false`) and text labels (`true`) (saved).
pub fn set_tribe_text_labels(use_text: bool) {
    with(|l| l.tribe_text_labels = use_text);
    save();
}
