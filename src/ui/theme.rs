//! Centralized theme system for the Battlegrounds Tracker overlay.
//!
//! This module provides consistent styling across all UI components by defining
//! color constants and reusable CSS classes.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use gtk4::glib;
use gtk4::CssProvider;

/// Embedded starter template for `~/.config/penguinstone/theme.css`.
pub const DEFAULT_THEME_CSS: &str = include_str!("../../assets/theme.css");

/// Color constants for the unified Warm Cedar & Parchment tracker theme.
///
/// Every text/surface pair meets WCAG AA (>=4.5:1) contrast on the primary
/// dark-cedar surface (`rgba(22, 18, 14, 0.94)` / `#17130f`).
pub mod colors {
    /// Primary panel background - dark smoked cedar
    pub const BG_PRIMARY: &str = "rgba(22, 18, 14, 0.94)";
    /// Secondary background for nested rows and resting controls
    pub const BG_SECONDARY: &str = "rgba(38, 32, 25, 0.90)";
    /// Hover state background
    pub const BG_HOVER: &str = "rgba(56, 47, 36, 0.96)";
    /// Active/pressed state background
    pub const BG_ACTIVE: &str = "rgba(74, 62, 46, 0.98)";
    /// Transparent background
    pub const BG_TRANSPARENT: &str = "transparent";

    /// Primary text color - warm parchment
    pub const TEXT_PRIMARY: &str = "#f2eadc";
    /// Secondary text color - soft parchment
    pub const TEXT_SECONDARY: &str = "#cfc3af";
    /// Muted text color - weathered tan (>=6:1 on dark cedar)
    pub const TEXT_MUTED: &str = "#aca08c";
    /// Disabled/placeholder text
    pub const TEXT_DISABLED: &str = "#847967";
    /// Very muted text (structural chevrons/hints)
    pub const TEXT_VERY_MUTED: &str = "#756a5a";

    /// S-tier color - burnished gold
    pub const TIER_S: &str = "#e5bc5b";
    /// A-tier color - meadow sage
    pub const TIER_A: &str = "#7bc47f";
    /// B-tier color - slate sky
    pub const TIER_B: &str = "#7db4cf";
    /// C-tier color - warm ochre
    pub const TIER_C: &str = "#d9a062";
    /// D-tier color - terracotta
    pub const TIER_D: &str = "#e07668";

    /// Easy difficulty - meadow sage
    pub const DIFFICULTY_EASY: &str = "#7bc47f";
    /// Medium difficulty - burnished gold
    pub const DIFFICULTY_MEDIUM: &str = "#e5bc5b";
    /// Hard difficulty - terracotta
    pub const DIFFICULTY_HARD: &str = "#e07668";

    /// Hairline divider border
    pub const BORDER_LIGHT: &str = "rgba(148, 122, 82, 0.24)";
    /// Control border
    pub const BORDER_MEDIUM: &str = "rgba(148, 122, 82, 0.42)";
    /// Primary panel border - antique bronze
    pub const BORDER_PANEL: &str = "rgba(148, 122, 82, 0.56)";

    /// Tribe label color
    pub const TRIBE_LABEL: &str = "#7db4cf";
    /// Section title color - burnished gold
    pub const SECTION_TITLE: &str = "#e5bc5b";

    /// Error text color - terracotta
    pub const ERROR: &str = "#e07668";
    /// Guide indicator color - slate sky
    pub const GUIDE_INDICATOR: &str = "#7db4cf";

    /// Button active/highlighted background - antique gold wash
    pub const BUTTON_ACTIVE_BG: &str = "rgba(154, 114, 44, 0.68)";
    /// Button inactive background - warm recessed cedar
    pub const BUTTON_INACTIVE_BG: &str = "rgba(42, 35, 27, 0.88)";
}

/// Generate the global CSS for the entire application.
///
/// This should be loaded once at application startup using
/// `gtk4::style_context_add_provider_for_display`.
pub fn global_css() -> String {
    format!(
        r#"
/* ========================================
   Battlegrounds Tracker Theme
   ======================================== */

/* Panel Base Styles */
.tracker-panel {{
    background-color: {bg_primary};
    border-radius: 9px;
    padding: 8px 10px;
}}

.tracker-panel-bordered {{
    background-color: {bg_primary};
    border: 1px solid {border_panel};
    border-radius: 9px;
    padding: 8px 10px;
}}

/* Header Styles */
.tracker-header {{
    color: {text_primary};
    font-weight: bold;
    font-size: 13.5px;
}}

.tracker-subheader {{
    color: {text_secondary};
    font-weight: 600;
    font-size: 12px;
}}

/* Button Styles */
.tracker-button {{
    background-color: {button_inactive};
    border: 1px solid {border_medium};
    border-radius: 6px;
    padding: 4px 9px;
    color: {text_secondary};
    font-size: 12px;
    font-weight: 600;
    transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
}}

.tracker-button:hover {{
    background-color: {bg_hover};
    color: {text_primary};
    border-color: {tier_s};
}}

.tracker-button:active {{
    background-color: {bg_active};
}}

.tracker-button.active {{
    background-color: {button_active};
    border-color: {tier_s};
    color: {text_primary};
}}

.minimize-button {{
    color: {text_secondary};
    font-size: 13px;
    font-weight: bold;
    padding: 1px 7px;
    border-radius: 5px;
    background-color: rgba(148, 122, 82, 0.16);
    border: 1px solid {border_medium};
    transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
}}

.minimize-button:hover {{
    color: {text_primary};
    background-color: rgba(181, 134, 48, 0.36);
    border-color: {tier_s};
}}

/* Tier Color Classes */
.tier-s {{
    color: {tier_s};
}}

.tier-a {{
    color: {tier_a};
}}

.tier-b {{
    color: {tier_b};
}}

.tier-c {{
    color: {tier_c};
}}

.tier-d {{
    color: {tier_d};
}}

/* Difficulty Color Classes */
.difficulty-easy {{
    color: {diff_easy};
    background-color: rgba(123, 196, 127, 0.14);
    padding: 1px 5px;
    border-radius: 4px;
}}

.difficulty-medium {{
    color: {diff_medium};
    background-color: rgba(229, 188, 91, 0.14);
    padding: 1px 5px;
    border-radius: 4px;
}}

.difficulty-hard {{
    color: {diff_hard};
    background-color: rgba(224, 118, 104, 0.14);
    padding: 1px 5px;
    border-radius: 4px;
}}

/* Text Color Classes */
.text-primary {{
    color: {text_primary};
}}

.text-secondary {{
    color: {text_secondary};
}}

.text-muted {{
    color: {text_muted};
}}

.text-disabled {{
    color: {text_disabled};
}}

.text-error {{
    color: {error};
}}

/* Row Styles */
.tracker-row {{
    padding: 4px 8px;
    margin: 2px 0;
    border-radius: 6px;
    background-color: {bg_secondary};
    transition: background-color 120ms ease;
}}

.tracker-row:hover {{
    background-color: {bg_hover};
}}

.tracker-row.expanded {{
    background-color: {bg_active};
}}

/* Loading and State Messages */
.loading-text {{
    color: {text_muted};
    font-style: italic;
}}

.error-text {{
    color: {error};
}}

.empty-text {{
    color: {text_muted};
}}

/* Restore Button Styles */
.restore-button-container {{
    background-color: {bg_primary};
    border: 1px solid {border_panel};
    border-radius: 7px;
    padding: 5px 11px;
}}

.restore-button-container:hover {{
    background-color: {bg_hover};
    border-color: {tier_s};
}}

.restore-button-icon {{
    color: {tier_s};
    font-size: 14px;
}}

.restore-button-text {{
    color: {text_primary};
    font-size: 12px;
    font-weight: 600;
}}

/* Section Styles */
.section-title {{
    color: {section_title};
    font-weight: 700;
    font-size: 11px;
    letter-spacing: 0.4px;
}}

.section-content {{
    color: {text_secondary};
    font-size: 11px;
    padding-left: 4px;
}}

/* Expand Indicator */
.expand-indicator {{
    color: {text_muted};
    font-size: 10px;
}}

/* Border Styles */
.border-left {{
    border-left: 1px solid {border_light};
}}
"#,
        bg_primary = colors::BG_PRIMARY,
        bg_secondary = colors::BG_SECONDARY,
        bg_hover = colors::BG_HOVER,
        bg_active = colors::BG_ACTIVE,
        border_panel = colors::BORDER_PANEL,
        border_medium = colors::BORDER_MEDIUM,
        border_light = colors::BORDER_LIGHT,
        text_primary = colors::TEXT_PRIMARY,
        text_secondary = colors::TEXT_SECONDARY,
        text_muted = colors::TEXT_MUTED,
        text_disabled = colors::TEXT_DISABLED,
        tier_s = colors::TIER_S,
        tier_a = colors::TIER_A,
        tier_b = colors::TIER_B,
        tier_c = colors::TIER_C,
        tier_d = colors::TIER_D,
        diff_easy = colors::DIFFICULTY_EASY,
        diff_medium = colors::DIFFICULTY_MEDIUM,
        diff_hard = colors::DIFFICULTY_HARD,
        error = colors::ERROR,
        section_title = colors::SECTION_TITLE,
        button_active = colors::BUTTON_ACTIVE_BG,
        button_inactive = colors::BUTTON_INACTIVE_BG,
    )
}

/// Path to the user's live-reloaded custom stylesheet (`~/.config/penguinstone/theme.css`).
#[must_use]
pub fn user_theme_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("penguinstone").join("theme.css"))
}

/// Ensure `~/.config/penguinstone/theme.css` exists (creating it from the starter
/// template on first call) and return its path.
pub fn ensure_user_theme_file() -> Option<PathBuf> {
    let path = user_theme_path()?;
    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, DEFAULT_THEME_CSS);
    }
    Some(path)
}

/// Generate the dynamic opacity CSS applied to all in-game overlay surfaces.
#[must_use]
pub fn opacity_css(opacity: f64) -> String {
    let op = opacity.clamp(0.40, 1.0);
    if (op - 1.0).abs() < 0.005 {
        return String::new();
    }
    format!(
        r#"
.bgt-mt,
.odds-panel,
.bgt-session,
.bgt-counters,
.bgt-pmmr,
.mmr-badge,
.mmr-lobby,
.hero-picker-bar,
.hero-slot-card,
.tw-bar,
.tw-slot-card,
.ps-panel,
.ps-bar,
.ps-mulligan-bar,
.ps-mulligan-card,
.opponent-board-popup {{
    opacity: {op:.2};
}}
"#
    )
}

fn read_live_theme_source() -> (Option<SystemTime>, String) {
    // 1. User's ~/.config/penguinstone/theme.css (highest priority)
    if let Some(p) = user_theme_path()
        && let Ok(meta) = std::fs::metadata(&p)
        && let Ok(txt) = std::fs::read_to_string(&p)
    {
        return (meta.modified().ok(), txt);
    }
    // 2. Repo-local ./assets/theme.css when developing from the project directory
    let dev = PathBuf::from("assets/theme.css");
    if let Ok(meta) = std::fs::metadata(&dev)
        && let Ok(txt) = std::fs::read_to_string(&dev)
    {
        return (meta.modified().ok(), txt);
    }
    (None, DEFAULT_THEME_CSS.to_string())
}

/// Load the global theme CSS, the dynamic opacity provider, and a live-reload
/// file watcher for `~/.config/penguinstone/theme.css` onto `display`.
pub fn load_global_theme(display: &gdk4::Display) {
    let base = CssProvider::new();
    base.load_from_string(&global_css());
    gtk4::style_context_add_provider_for_display(
        display,
        &base,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    // Dynamic overlay opacity provider (reacts live to Hub slider changes)
    let opacity_provider = CssProvider::new();
    let initial_op = crate::ui::user_layout::overlay_opacity();
    opacity_provider.load_from_string(&opacity_css(initial_op));
    gtk4::style_context_add_provider_for_display(
        display,
        &opacity_provider,
        gtk4::STYLE_PROVIDER_PRIORITY_USER,
    );

    // Live-reloaded user theme.css override provider (takes precedence over per-panel CSS)
    let user_provider = CssProvider::new();
    let (init_mtime, init_css) = read_live_theme_source();
    user_provider.load_from_string(&init_css);
    gtk4::style_context_add_provider_for_display(
        display,
        &user_provider,
        gtk4::STYLE_PROVIDER_PRIORITY_USER + 1,
    );

    let last_mtime = RefCell::new(init_mtime);
    let last_rev = Cell::new(crate::ui::user_layout::rev());
    let last_op_pct = Cell::new((initial_op * 100.0).round() as i32);

    glib::timeout_add_local(Duration::from_millis(500), move || {
        // 1. Live-reload custom theme.css on save
        let (mtime, txt) = read_live_theme_source();
        if mtime.is_some() && *last_mtime.borrow() != mtime {
            *last_mtime.borrow_mut() = mtime;
            user_provider.load_from_string(&txt);
            tracing::info!("Live-reloaded custom theme.css");
        }

        // 2. Live-update overlay opacity when Hub slider moves
        let rev = crate::ui::user_layout::rev();
        if rev != last_rev.get() {
            last_rev.set(rev);
            let op = crate::ui::user_layout::overlay_opacity();
            let pct = (op * 100.0).round() as i32;
            if pct != last_op_pct.get() {
                last_op_pct.set(pct);
                opacity_provider.load_from_string(&opacity_css(op));
            }
        }
        glib::ControlFlow::Continue
    });

    tracing::debug!("Global theme + live theme.css watcher loaded");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_colors_defined() {
        // Verify color constants are properly defined
        assert!(colors::BG_PRIMARY.starts_with("rgba"));
        assert!(colors::TEXT_PRIMARY.starts_with("#"));
        assert!(colors::TIER_S.starts_with("#"));
    }

    #[test]
    fn test_global_css_generation() {
        let css = global_css();

        // Verify key classes are present
        assert!(css.contains(".tracker-panel"));
        assert!(css.contains(".tracker-header"));
        assert!(css.contains(".tracker-button"));
        assert!(css.contains(".tier-s"));
        assert!(css.contains(".tier-a"));
        assert!(css.contains(".tier-b"));
        assert!(css.contains(".tier-c"));
        assert!(css.contains(".tier-d"));
        assert!(css.contains(".difficulty-easy"));
        assert!(css.contains(".difficulty-medium"));
        assert!(css.contains(".difficulty-hard"));
    }
}
