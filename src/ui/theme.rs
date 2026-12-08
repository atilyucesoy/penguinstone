//! Centralized theme system for the Battlegrounds Tracker overlay.
//!
//! This module provides consistent styling across all UI components by defining
//! color constants and reusable CSS classes.

use gtk4::CssProvider;

/// Color constants for the tracker theme.
pub mod colors {
    /// Primary panel background - dark purple-gray with high opacity
    pub const BG_PRIMARY: &str = "rgba(20, 20, 30, 0.95)";
    /// Secondary background for hover states and nested elements
    pub const BG_SECONDARY: &str = "rgba(40, 40, 50, 0.6)";
    /// Hover state background
    pub const BG_HOVER: &str = "rgba(60, 60, 80, 0.8)";
    /// Active/pressed state background
    pub const BG_ACTIVE: &str = "rgba(80, 80, 100, 0.9)";
    /// Transparent background
    pub const BG_TRANSPARENT: &str = "transparent";

    /// Primary text color - white
    pub const TEXT_PRIMARY: &str = "#ffffff";
    /// Secondary text color - light gray
    pub const TEXT_SECONDARY: &str = "#cccccc";
    /// Muted text color - medium gray
    pub const TEXT_MUTED: &str = "#aaaaaa";
    /// Disabled/placeholder text
    pub const TEXT_DISABLED: &str = "#888888";
    /// Very muted text
    pub const TEXT_VERY_MUTED: &str = "#666666";

    /// S-tier color - gold
    pub const TIER_S: &str = "#ffd700";
    /// A-tier color - green
    pub const TIER_A: &str = "#44ff44";
    /// B-tier color - blue
    pub const TIER_B: &str = "#4488ff";
    /// C-tier color - orange
    pub const TIER_C: &str = "#ff9944";
    /// D-tier color - red
    pub const TIER_D: &str = "#ff4444";

    /// Easy difficulty - green
    pub const DIFFICULTY_EASY: &str = "#44ff44";
    /// Medium difficulty - orange
    pub const DIFFICULTY_MEDIUM: &str = "#ffaa00";
    /// Hard difficulty - red
    pub const DIFFICULTY_HARD: &str = "#ff4444";

    /// Border color - subtle white
    pub const BORDER_LIGHT: &str = "rgba(255, 255, 255, 0.1)";
    /// Border color - medium visibility
    pub const BORDER_MEDIUM: &str = "rgba(255, 255, 255, 0.2)";
    /// Panel border - gray-blue
    pub const BORDER_PANEL: &str = "rgba(100, 100, 120, 0.6)";

    /// Tribe label color
    pub const TRIBE_LABEL: &str = "#88aacc";
    /// Section title color
    pub const SECTION_TITLE: &str = "#aaaacc";

    /// Error text color
    pub const ERROR: &str = "#ff6666";
    /// Guide indicator color
    pub const GUIDE_INDICATOR: &str = "#88ccff";

    /// Button active/highlighted background
    pub const BUTTON_ACTIVE_BG: &str = "rgba(100, 100, 140, 0.8)";
    /// Button inactive background
    pub const BUTTON_INACTIVE_BG: &str = "rgba(40, 40, 60, 0.6)";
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
    border-radius: 8px;
    padding: 8px;
}}

.tracker-panel-bordered {{
    background-color: {bg_primary};
    border: 1px solid {border_panel};
    border-radius: 8px;
    padding: 8px;
}}

/* Header Styles */
.tracker-header {{
    color: {text_primary};
    font-weight: bold;
    font-size: 14px;
}}

.tracker-subheader {{
    color: {text_secondary};
    font-weight: 600;
    font-size: 12px;
}}

/* Button Styles */
.tracker-button {{
    background-color: {button_inactive};
    border-radius: 4px;
    padding: 4px 8px;
    color: {text_secondary};
    font-size: 12px;
    font-weight: 500;
}}

.tracker-button:hover {{
    background-color: {bg_hover};
    color: {text_primary};
}}

.tracker-button.active {{
    background-color: {button_active};
    color: {text_primary};
}}

.minimize-button {{
    color: {text_disabled};
    font-size: 16px;
    font-weight: bold;
    padding: 2px 8px;
    border-radius: 4px;
    background-color: rgba(255, 255, 255, 0.05);
}}

.minimize-button:hover {{
    color: {text_primary};
    background-color: rgba(255, 255, 255, 0.15);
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
    background-color: rgba(68, 255, 68, 0.1);
    padding: 1px 4px;
    border-radius: 3px;
}}

.difficulty-medium {{
    color: {diff_medium};
    background-color: rgba(255, 170, 0, 0.1);
    padding: 1px 4px;
    border-radius: 3px;
}}

.difficulty-hard {{
    color: {diff_hard};
    background-color: rgba(255, 68, 68, 0.1);
    padding: 1px 4px;
    border-radius: 3px;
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
    border-radius: 4px;
    background-color: rgba(255, 255, 255, 0.03);
}}

.tracker-row:hover {{
    background-color: rgba(255, 255, 255, 0.08);
}}

.tracker-row.expanded {{
    background-color: rgba(255, 255, 255, 0.06);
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
    color: {text_disabled};
}}

/* Restore Button Styles */
.restore-button-container {{
    background-color: {bg_primary};
    border-radius: 6px;
    padding: 6px 12px;
}}

.restore-button-container:hover {{
    background-color: {bg_hover};
}}

.restore-button-icon {{
    color: {text_disabled};
    font-size: 14px;
}}

.restore-button-text {{
    color: {text_secondary};
    font-size: 12px;
    font-weight: 500;
}}

/* Section Styles */
.section-title {{
    color: {section_title};
    font-weight: 600;
    font-size: 11px;
    text-transform: uppercase;
}}

.section-content {{
    color: {text_secondary};
    font-size: 11px;
    padding-left: 4px;
}}

/* Expand Indicator */
.expand-indicator {{
    color: {text_very_muted};
    font-size: 10px;
}}

/* Border Styles */
.border-left {{
    border-left: 2px solid {border_light};
}}
"#,
        bg_primary = colors::BG_PRIMARY,
        bg_hover = colors::BG_HOVER,
        border_panel = colors::BORDER_PANEL,
        border_light = colors::BORDER_LIGHT,
        text_primary = colors::TEXT_PRIMARY,
        text_secondary = colors::TEXT_SECONDARY,
        text_muted = colors::TEXT_MUTED,
        text_disabled = colors::TEXT_DISABLED,
        text_very_muted = colors::TEXT_VERY_MUTED,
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

/// Load the global theme CSS into the display's style context.
///
/// This should be called once at application startup before creating any windows.
pub fn load_global_theme(display: &gdk4::Display) {
    let css = CssProvider::new();
    css.load_from_string(&global_css());

    gtk4::style_context_add_provider_for_display(
        display,
        &css,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    tracing::debug!("Global theme CSS loaded");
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
