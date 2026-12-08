//! ViewModel for composition guides display.
//!
//! Manages the state for displaying Battlegrounds composition guides
//! (Murlocs, Mechs, Dragons, etc.) with tier grouping and strategic info.

use crate::services::api::hsreplay::{CompositionGuide, strip_card_references};

/// Loading state for async operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompositionLoadingState {
    /// Not loaded yet
    #[default]
    Idle,
    /// Currently fetching from API
    Loading,
    /// Successfully loaded
    Loaded,
    /// Failed to load
    Error,
}

/// A composition guide with display-ready information.
#[derive(Debug, Clone)]
pub struct CompositionGuideDisplay {
    /// Unique identifier
    pub id: i32,
    /// Display name (e.g., "Divine Shield Mechs")
    pub name: String,
    /// Tier letter (S, A, B, C, D)
    pub tier_letter: char,
    /// Tier number (1-5) for sorting
    pub tier: i32,
    /// Rank within tier for ordering
    pub tier_rank: i32,
    /// Difficulty text ("Easy", "Medium", "Hard")
    pub difficulty: String,
    /// Primary tribe name
    pub tribe: String,
    /// Brief summary (card references stripped)
    pub summary: String,
    /// How to play guide (card references stripped)
    pub how_to_play: String,
    /// When to commit to this comp (card references stripped)
    pub when_to_commit: String,
    /// Common enablers (card references stripped)
    pub common_enablers: String,
    /// HSReplay race id of the main tribe.
    pub primary_tribe: i32,
    /// DBF ids of the core minions.
    pub core_cards: Vec<i32>,
    /// DBF ids of the add-on minions.
    pub addon_cards: Vec<i32>,
    /// Card id of the comp's signature minion (for its art).
    pub representative_card: String,
}

impl CompositionGuideDisplay {
    /// Create a display model from an API composition guide.
    pub fn from_api_guide(guide: &CompositionGuide) -> Self {
        Self {
            id: guide.id,
            name: guide.name.clone(),
            tier_letter: guide.tier_letter(),
            tier: guide.tier,
            tier_rank: guide.tier_rank,
            difficulty: guide.difficulty_text().to_string(),
            tribe: guide.tribe_name().to_string(),
            summary: strip_card_references(&guide.summary),
            how_to_play: strip_card_references(&guide.how_to_play),
            when_to_commit: strip_card_references(&guide.when_to_commit),
            common_enablers: strip_card_references(&guide.common_enablers),
            primary_tribe: guide.primary_tribe,
            core_cards: guide.core_cards.clone(),
            addon_cards: guide.addon_cards.clone(),
            representative_card: guide.representative_card.clone(),
        }
    }

    /// Get CSS class for tier coloring.
    pub fn tier_css_class(&self) -> &'static str {
        match self.tier {
            1 => "tier-s",
            2 => "tier-a",
            3 => "tier-b",
            4 => "tier-c",
            _ => "tier-d",
        }
    }
}

/// A group of compositions by tier.
#[derive(Debug, Clone)]
pub struct TierGroup {
    /// Tier letter (S, A, B, C, D)
    pub tier_letter: char,
    /// Tier number for CSS class
    pub tier: i32,
    /// Compositions in this tier, sorted by tier_rank
    pub compositions: Vec<CompositionGuideDisplay>,
}

impl TierGroup {
    /// Get CSS class for tier coloring.
    pub fn tier_css_class(&self) -> &'static str {
        match self.tier {
            1 => "tier-s",
            2 => "tier-a",
            3 => "tier-b",
            4 => "tier-c",
            _ => "tier-d",
        }
    }
}

/// ViewModel for composition guides panel.
///
/// Manages the state for displaying composition guides with tier grouping.
/// Visibility is controlled externally by the control bar toggle buttons.
#[derive(Debug, Default)]
pub struct CompositionGuidesViewModel {
    /// All composition guides from API
    guides: Vec<CompositionGuideDisplay>,
    /// Guides grouped by tier
    tier_groups: Vec<TierGroup>,
    /// Current loading state
    loading_state: CompositionLoadingState,
    /// Error message if loading failed
    error_message: Option<String>,
    /// Whether the panel is visible (user toggle)
    visible: bool,
    /// Currently expanded composition ID (for detailed view)
    expanded_id: Option<i32>,
}

impl CompositionGuidesViewModel {
    /// Create a new composition guides viewmodel.
    pub fn new() -> Self {
        Self::default()
    }

    /// Get all guides.
    pub fn guides(&self) -> &[CompositionGuideDisplay] {
        &self.guides
    }

    /// Get guides grouped by tier.
    pub fn tier_groups(&self) -> &[TierGroup] {
        &self.tier_groups
    }

    /// Get the current loading state.
    pub fn loading_state(&self) -> CompositionLoadingState {
        self.loading_state
    }

    /// Check if currently loading.
    pub fn is_loading(&self) -> bool {
        self.loading_state == CompositionLoadingState::Loading
    }

    /// Check if guides are loaded.
    pub fn is_loaded(&self) -> bool {
        self.loading_state == CompositionLoadingState::Loaded
    }

    /// Check if there was an error.
    pub fn has_error(&self) -> bool {
        self.loading_state == CompositionLoadingState::Error
    }

    /// Get the error message if any.
    pub fn error_message(&self) -> Option<&str> {
        self.error_message.as_deref()
    }

    /// Check if the panel should be visible.
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Get the currently expanded composition ID.
    pub fn expanded_id(&self) -> Option<i32> {
        self.expanded_id
    }

    /// Check if a specific composition is expanded.
    pub fn is_expanded(&self, id: i32) -> bool {
        self.expanded_id == Some(id)
    }

    /// Set loading state to Loading.
    pub fn set_loading(&mut self) {
        self.loading_state = CompositionLoadingState::Loading;
        self.error_message = None;
    }

    /// Set composition guides from API response.
    ///
    /// Converts API guides to display models and groups by tier.
    /// Automatically shows the panel when guides are successfully loaded.
    pub fn set_guides(&mut self, api_guides: Vec<CompositionGuide>) {
        // Convert to display models
        self.guides = api_guides
            .iter()
            .map(CompositionGuideDisplay::from_api_guide)
            .collect();

        // Sort by tier and tier_rank
        self.guides.sort_by(|a, b| {
            a.tier
                .cmp(&b.tier)
                .then_with(|| a.tier_rank.cmp(&b.tier_rank))
        });

        // Group by tier
        self.tier_groups = self.create_tier_groups();

        self.loading_state = CompositionLoadingState::Loaded;
        self.error_message = None;

        // Auto-show panel when guides are loaded successfully
        // (Until keyboard shortcut toggle is implemented)
        if !self.guides.is_empty() {
            self.visible = true;
        }
    }

    /// Create tier groups from sorted guides.
    fn create_tier_groups(&self) -> Vec<TierGroup> {
        let mut groups: Vec<TierGroup> = Vec::new();

        for guide in &self.guides {
            // Find or create group for this tier
            if let Some(group) = groups.iter_mut().find(|g| g.tier == guide.tier) {
                group.compositions.push(guide.clone());
            } else {
                groups.push(TierGroup {
                    tier_letter: guide.tier_letter,
                    tier: guide.tier,
                    compositions: vec![guide.clone()],
                });
            }
        }

        groups
    }

    /// Set an error state.
    pub fn set_error(&mut self, message: String) {
        self.loading_state = CompositionLoadingState::Error;
        self.error_message = Some(message);
    }

    /// Toggle panel visibility.
    pub fn toggle_visibility(&mut self) {
        self.visible = !self.visible;
    }

    /// Show the panel.
    pub fn show(&mut self) {
        self.visible = true;
    }

    /// Hide the panel.
    pub fn hide(&mut self) {
        self.visible = false;
    }

    /// Toggle expansion of a composition.
    ///
    /// If the composition is already expanded, collapse it.
    /// Otherwise, expand it (and collapse any other).
    pub fn toggle_expanded(&mut self, id: i32) {
        if self.expanded_id == Some(id) {
            self.expanded_id = None;
        } else {
            self.expanded_id = Some(id);
        }
    }

    /// Collapse any expanded composition.
    pub fn collapse_all(&mut self) {
        self.expanded_id = None;
    }

    /// Get total number of guides.
    pub fn guide_count(&self) -> usize {
        self.guides.len()
    }

    /// Check if there are any guides.
    pub fn has_guides(&self) -> bool {
        !self.guides.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_api_guide(id: i32, name: &str, tier: i32, tier_rank: i32) -> CompositionGuide {
        CompositionGuide {
            id,
            name: name.to_string(),
            tier,
            tier_rank,
            difficulty: 1,
            primary_tribe: 17, // Mech
            core_cards: vec![],
            addon_cards: vec![],
            representative_card: String::new(),
            how_to_play: "Use [[Card Name||123]] wisely".to_string(),
            when_to_commit: "When you find [[Key Card||456]]".to_string(),
            common_enablers: "[[Enabler||789]]".to_string(),
            summary: "A strong comp".to_string(),
            hidden: false,
        }
    }

    #[test]
    fn test_viewmodel_new() {
        let vm = CompositionGuidesViewModel::new();
        assert!(vm.guides().is_empty());
        assert!(vm.tier_groups().is_empty());
        assert_eq!(vm.loading_state(), CompositionLoadingState::Idle);
        assert!(!vm.is_visible());
        assert!(!vm.is_loading());
        assert!(!vm.has_error());
    }

    #[test]
    fn test_set_guides() {
        let mut vm = CompositionGuidesViewModel::new();
        let guides = vec![
            make_api_guide(1, "S Tier Comp", 1, 1),
            make_api_guide(2, "A Tier Comp", 2, 1),
            make_api_guide(3, "Another S Tier", 1, 2),
        ];

        vm.set_guides(guides);

        assert_eq!(vm.guide_count(), 3);
        assert!(vm.is_loaded());
        assert!(vm.has_guides());

        // Check tier groups
        let groups = vm.tier_groups();
        assert_eq!(groups.len(), 2); // S and A tiers

        // S tier should have 2 comps
        let s_tier = groups.iter().find(|g| g.tier == 1).unwrap();
        assert_eq!(s_tier.compositions.len(), 2);
        assert_eq!(s_tier.tier_letter, 'S');

        // A tier should have 1 comp
        let a_tier = groups.iter().find(|g| g.tier == 2).unwrap();
        assert_eq!(a_tier.compositions.len(), 1);
        assert_eq!(a_tier.tier_letter, 'A');
    }

    #[test]
    fn test_set_error() {
        let mut vm = CompositionGuidesViewModel::new();
        vm.set_error("API unavailable".to_string());

        assert!(vm.has_error());
        assert_eq!(vm.error_message(), Some("API unavailable"));
        assert_eq!(vm.loading_state(), CompositionLoadingState::Error);
    }

    #[test]
    fn test_visibility_toggle() {
        let mut vm = CompositionGuidesViewModel::new();
        assert!(!vm.is_visible());

        vm.toggle_visibility();
        assert!(vm.is_visible());

        vm.toggle_visibility();
        assert!(!vm.is_visible());

        vm.show();
        assert!(vm.is_visible());

        vm.hide();
        assert!(!vm.is_visible());
    }

    #[test]
    fn test_expanded_toggle() {
        let mut vm = CompositionGuidesViewModel::new();
        assert!(vm.expanded_id().is_none());

        vm.toggle_expanded(42);
        assert_eq!(vm.expanded_id(), Some(42));
        assert!(vm.is_expanded(42));
        assert!(!vm.is_expanded(99));

        // Toggle same ID collapses it
        vm.toggle_expanded(42);
        assert!(vm.expanded_id().is_none());

        // Expand different ID
        vm.toggle_expanded(42);
        vm.toggle_expanded(99);
        assert_eq!(vm.expanded_id(), Some(99)); // Only 99 is expanded

        vm.collapse_all();
        assert!(vm.expanded_id().is_none());
    }

    #[test]
    fn test_guide_display_strips_card_references() {
        let api_guide = make_api_guide(1, "Test", 1, 1);
        let display = CompositionGuideDisplay::from_api_guide(&api_guide);

        // Card references should be stripped
        assert_eq!(display.how_to_play, "Use Card Name wisely");
        assert_eq!(display.when_to_commit, "When you find Key Card");
        assert_eq!(display.common_enablers, "Enabler");
    }

    #[test]
    fn test_tier_css_class() {
        let mut guide = CompositionGuideDisplay::from_api_guide(&make_api_guide(1, "Test", 1, 1));

        guide.tier = 1;
        assert_eq!(guide.tier_css_class(), "tier-s");

        guide.tier = 2;
        assert_eq!(guide.tier_css_class(), "tier-a");

        guide.tier = 3;
        assert_eq!(guide.tier_css_class(), "tier-b");

        guide.tier = 4;
        assert_eq!(guide.tier_css_class(), "tier-c");

        guide.tier = 5;
        assert_eq!(guide.tier_css_class(), "tier-d");
    }

    #[test]
    fn test_loading_state() {
        let mut vm = CompositionGuidesViewModel::new();
        assert_eq!(vm.loading_state(), CompositionLoadingState::Idle);

        vm.set_loading();
        assert!(vm.is_loading());
        assert!(!vm.has_error());

        vm.set_guides(vec![]);
        assert!(vm.is_loaded());
        assert!(!vm.is_loading());
    }
}
