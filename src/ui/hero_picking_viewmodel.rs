//! ViewModel for hero picking statistics display.
//!
//! Manages the state for displaying hero choices and their statistics
//! during the hero selection phase in Battlegrounds.

use crate::core::entity::EntityId;
use crate::services::bg_hero_stats::{
    HeroMultiMmrStats, MmrBracket, normalize_hero_card_id,
};
use crate::services::log_parser::HeroChoice;

/// A hero choice with display-ready information.
#[derive(Debug, Clone, PartialEq)]
pub struct HeroChoiceDisplay {
    /// Entity ID from the game log
    pub entity_id: EntityId,
    /// Card ID (e.g., "TB_BaconShop_HERO_67")
    pub card_id: String,
    /// Numeric DBF ID for API queries (None if not resolved)
    pub dbf_id: Option<i32>,
    /// Hero name for display
    pub name: String,
    /// Statistics for this hero in the active bracket (None if not loaded)
    pub stats: Option<HeroStatsDisplay>,
    /// Full multi-MMR statistics bundle (All, Top 25%, Top 10%, Top 1%)
    pub multi_stats: Option<HeroMultiMmrStats>,
    /// Text guide for this hero (None if not loaded)
    pub guide: Option<String>,
}

impl HeroChoiceDisplay {
    /// Create a new hero choice display from a log parser HeroChoice.
    pub fn from_hero_choice(choice: &HeroChoice) -> Self {
        Self {
            entity_id: choice.entity_id,
            card_id: choice.card_id.clone(),
            dbf_id: None, // Will be resolved from card database
            name: choice.name.clone(),
            stats: None,
            multi_stats: None,
            guide: None,
        }
    }

    /// Create a new hero choice display with all fields.
    pub fn new(entity_id: EntityId, card_id: String, name: String) -> Self {
        Self {
            entity_id,
            card_id,
            dbf_id: None,
            name,
            stats: None,
            multi_stats: None,
            guide: None,
        }
    }

    /// Set the DBF ID for this hero.
    pub fn with_dbf_id(mut self, dbf_id: i32) -> Self {
        self.dbf_id = Some(dbf_id);
        self
    }

    /// Set the statistics for this hero.
    pub fn with_stats(mut self, stats: HeroStatsDisplay) -> Self {
        self.stats = Some(stats);
        self
    }

    /// Set the guide text for this hero.
    pub fn with_guide(mut self, guide: String) -> Self {
        self.guide = Some(guide);
        self
    }

    /// Check if this hero has displayable info (stats or guide).
    pub fn has_info(&self) -> bool {
        self.stats.is_some() || self.guide.is_some()
    }
}

/// Statistics for a hero choice.
#[derive(Debug, Clone, PartialEq)]
pub struct HeroStatsDisplay {
    /// Tier (1=S, 2=A, 3=B, 4=C, 5=D)
    pub tier: i32,
    /// Average placement (1.0 - 8.0)
    pub avg_placement: f64,
    /// Pick rate as percentage (0.0 - 100.0)
    pub pick_rate: f64,
}

impl HeroStatsDisplay {
    /// Create new hero stats.
    pub fn new(tier: i32, avg_placement: f64, pick_rate: f64) -> Self {
        Self {
            tier,
            avg_placement,
            pick_rate,
        }
    }

    /// Get tier as letter grade (S, A, B, C, D).
    pub fn tier_letter(&self) -> char {
        match self.tier {
            1 => 'S',
            2 => 'A',
            3 => 'B',
            4 => 'C',
            _ => 'D',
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

    /// Get average placement formatted as string (e.g., "4.25").
    pub fn avg_placement_str(&self) -> String {
        format!("{:.2}", self.avg_placement)
    }

    /// Get pick rate formatted as percentage string (e.g., "15.3%").
    pub fn pick_rate_str(&self) -> String {
        format!("{:.1}%", self.pick_rate)
    }
}

/// Loading state for async operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LoadingState {
    /// Not loading, idle state
    #[default]
    Idle,
    /// Currently loading stats from API
    Loading,
    /// Stats loaded successfully
    Loaded,
    /// Loading failed with error
    Error,
}

/// ViewModel for hero picking panel.
///
/// Manages the state for displaying hero choices and their statistics
/// during the hero selection phase and post-selection guide access.
/// Visibility is controlled externally by the control bar toggle buttons.
#[derive(Debug, Default)]
pub struct HeroPickingViewModel {
    /// Available hero choices (during selection) or just the selected hero (post-selection)
    choices: Vec<HeroChoiceDisplay>,
    /// Current loading state
    loading_state: LoadingState,
    /// Error message if loading failed
    error_message: Option<String>,
    /// Whether the hero picking panel should be visible
    visible: bool,
    /// Whether hero was selected while still loading (catchup mode).
    /// If true, panel should filter to selected hero after guides/stats arrive.
    hero_selected_pending: bool,
    /// Index of the selected hero in choices (None during selection phase)
    selected_hero_index: Option<usize>,
    /// Active MMR bracket used for sorting & primary tier display
    selected_bracket: MmrBracket,
}

impl HeroPickingViewModel {
    /// Create a new hero picking viewmodel.
    pub fn new() -> Self {
        Self::default()
    }

    /// Get the current hero choices.
    pub fn choices(&self) -> &[HeroChoiceDisplay] {
        &self.choices
    }

    /// Get the current loading state.
    pub fn loading_state(&self) -> LoadingState {
        self.loading_state
    }

    /// Check if currently loading.
    pub fn is_loading(&self) -> bool {
        self.loading_state == LoadingState::Loading
    }

    /// Check if stats are loaded.
    pub fn is_loaded(&self) -> bool {
        self.loading_state == LoadingState::Loaded
    }

    /// Check if there was an error.
    pub fn has_error(&self) -> bool {
        self.loading_state == LoadingState::Error
    }

    /// Get the error message if any.
    pub fn error_message(&self) -> Option<&str> {
        self.error_message.as_deref()
    }

    /// Check if the panel should be visible.
    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Mark that hero was selected while still loading.
    ///
    /// This is used during catchup mode when HeroSelected fires before the
    /// API response arrives. The panel will stay visible until guides/stats
    /// load, then hide automatically.
    pub fn mark_hero_selected(&mut self) {
        self.hero_selected_pending = true;
    }

    /// Check if hero selection is pending (selected while loading).
    pub fn is_hero_selected_pending(&self) -> bool {
        self.hero_selected_pending
    }

    /// Check if a hero has been selected (post-selection phase).
    pub fn is_hero_selected(&self) -> bool {
        self.selected_hero_index.is_some()
    }

    /// Get the selected hero, if any.
    pub fn selected_hero(&self) -> Option<&HeroChoiceDisplay> {
        self.selected_hero_index
            .and_then(|idx| self.choices.get(idx))
    }

    /// Replace one offered hero slot in-place when a Battlegrounds reroll token is used.
    pub fn on_hero_rerolled(
        &mut self,
        entity_id: EntityId,
        card_id: String,
        name: String,
        multi_stats: Option<HeroMultiMmrStats>,
    ) -> bool {
        let bracket = self.selected_bracket;
        let Some(choice) = self.choices.iter_mut().find(|c| c.entity_id == entity_id) else {
            return false;
        };
        choice.card_id = card_id;
        choice.name = name;
        choice.dbf_id = None;
        choice.guide = None;
        choice.stats = multi_stats.as_ref().and_then(|m| {
            m.get(bracket)
                .map(|s| HeroStatsDisplay::new(s.tier, s.avg_placement, s.pick_rate))
        });
        choice.multi_stats = multi_stats;
        self.loading_state = LoadingState::Loaded;
        true
    }

    /// Handle hero selection: filter to selected hero.
    ///
    /// This is called when the player selects a hero. Instead of clearing,
    /// we keep the selected hero's guide accessible throughout the game.
    /// Visibility is controlled by the control bar HG/CG toggle.
    ///
    /// Returns true if the hero was found and selected, false otherwise.
    pub fn on_hero_selected(&mut self, card_id: &str) -> bool {
        // Find the index of the selected hero
        if let Some(idx) = self.choices.iter().position(|c| c.card_id == card_id) {
            // Keep only the selected hero
            let selected = self.choices.remove(idx);
            self.choices.clear();
            self.choices.push(selected);
            self.selected_hero_index = Some(0); // It's now at index 0
            self.hero_selected_pending = false;

            true
        } else {
            // Hero not found in choices (shouldn't happen normally)
            false
        }
    }

    /// Handle hero selection during catchup mode (hero selected while still loading).
    ///
    /// Sets the pending flag and stores the card_id to filter later when guides arrive.
    pub fn on_hero_selected_pending(&mut self, card_id: &str) {
        self.hero_selected_pending = true;
        // Store the card_id by finding its index (if available)
        if let Some(idx) = self.choices.iter().position(|c| c.card_id == card_id) {
            self.selected_hero_index = Some(idx);
        }
    }

    /// Finalize pending hero selection after guides/stats arrive.
    ///
    /// Called by set_stats/set_guides when hero_selected_pending is true.
    /// Filters to selected hero. Visibility is controlled by the control bar.
    fn finalize_pending_selection(&mut self) {
        if let Some(idx) = self.selected_hero_index.filter(|&i| i < self.choices.len()) {
            // Keep only the selected hero
            let selected = self.choices.remove(idx);
            self.choices.clear();
            self.choices.push(selected);
            self.selected_hero_index = Some(0);
        }
        self.hero_selected_pending = false;
    }

    /// Set the hero choices from log parser events.
    ///
    /// This clears any existing stats and sets loading state to Loading.
    pub fn set_choices(&mut self, choices: Vec<HeroChoice>) {
        self.choices = choices
            .iter()
            .map(HeroChoiceDisplay::from_hero_choice)
            .collect();
        self.loading_state = LoadingState::Loading;
        self.error_message = None;
        self.visible = true;
    }

    /// Set DBF IDs for choices by looking up card IDs.
    ///
    /// Call this after set_choices with a lookup function.
    pub fn resolve_dbf_ids<F>(&mut self, lookup: F)
    where
        F: Fn(&str) -> Option<i32>,
    {
        for choice in &mut self.choices {
            if choice.dbf_id.is_none() {
                choice.dbf_id = lookup(&choice.card_id);
            }
        }
    }

    /// Set DBF ID for a specific card by card_id.
    ///
    /// Used when DBF IDs are resolved externally and sent via message.
    pub fn set_dbf_id_for_card(&mut self, card_id: &str, dbf_id: i32) {
        if let Some(choice) = self.choices.iter_mut().find(|c| c.card_id == card_id) {
            choice.dbf_id = Some(dbf_id);
        }
    }

    /// Get the active MMR bracket.
    pub fn selected_bracket(&self) -> MmrBracket {
        self.selected_bracket
    }

    /// Look up the live MMR threshold for a bracket from any loaded hero's metadata.
    pub fn mmr_cutoff(&self, bracket: MmrBracket) -> Option<u32> {
        self.choices
            .iter()
            .filter_map(|c| c.multi_stats.as_ref())
            .find_map(|ms| ms.mmr_cutoffs.get(&bracket).copied())
    }

    /// Switch the active MMR bracket, updating each choice's primary `stats`
    /// while preserving left-to-right screen slot order (`Entities[0..n]`).
    pub fn set_bracket(&mut self, bracket: MmrBracket) {
        self.selected_bracket = bracket;
        for choice in &mut self.choices {
            if let Some(ref multi) = choice.multi_stats
                && let Some(stat) = multi.get(bracket)
            {
                choice.stats = Some(HeroStatsDisplay::new(
                    stat.tier,
                    stat.avg_placement,
                    stat.pick_rate,
                ));
            }
        }
    }

    /// Set multi-MMR stats for heroes by card ID (handles skin normalization).
    pub fn set_multi_stats(&mut self, stats: Vec<(String, HeroMultiMmrStats)>) {
        let bracket = self.selected_bracket;
        for (card_id, multi) in stats {
            let norm = normalize_hero_card_id(&card_id);
            if let Some(choice) = self
                .choices
                .iter_mut()
                .find(|c| c.card_id == card_id || normalize_hero_card_id(&c.card_id) == norm)
            {
                if let Some(stat) = multi.get(bracket) {
                    choice.stats = Some(HeroStatsDisplay::new(
                        stat.tier,
                        stat.avg_placement,
                        stat.pick_rate,
                    ));
                }
                choice.multi_stats = Some(multi);
            }
        }
        self.loading_state = LoadingState::Loaded;
        if self.hero_selected_pending {
            self.finalize_pending_selection();
        }
    }

    /// Set stats for heroes by DBF ID.
    ///
    /// Stats are matched to choices by DBF ID.
    /// If hero was already selected (catchup mode), filters to selected hero and auto-minimizes.
    pub fn set_stats(&mut self, stats: Vec<(i32, HeroStatsDisplay)>) {
        for (dbf_id, hero_stats) in stats {
            if let Some(choice) = self.choices.iter_mut().find(|c| c.dbf_id == Some(dbf_id)) {
                choice.stats = Some(hero_stats);
            }
        }
        self.loading_state = LoadingState::Loaded;
        // If hero was selected during loading (catchup), finalize the selection
        if self.hero_selected_pending {
            self.finalize_pending_selection();
        }
    }

    /// Set guides for heroes by DBF ID.
    ///
    /// Guides are matched to choices by DBF ID.
    /// If hero was already selected (catchup mode), filters to selected hero and auto-minimizes.
    pub fn set_guides(&mut self, guides: Vec<(i32, String)>) {
        for (dbf_id, guide_text) in guides {
            if let Some(choice) = self.choices.iter_mut().find(|c| c.dbf_id == Some(dbf_id)) {
                choice.guide = Some(guide_text);
            }
        }
        self.loading_state = LoadingState::Loaded;
        // If hero was selected during loading (catchup), finalize the selection
        if self.hero_selected_pending {
            self.finalize_pending_selection();
        }
    }

    /// Set an error state.
    pub fn set_error(&mut self, message: String) {
        self.loading_state = LoadingState::Error;
        self.error_message = Some(message);
    }

    /// Sort choices by average placement (best first).
    ///
    /// Heroes without stats are placed at the end.
    pub fn sort_by_placement(&mut self) {
        self.choices.sort_by(|a, b| {
            match (&a.stats, &b.stats) {
                (Some(a_stats), Some(b_stats)) => {
                    // Lower placement is better
                    a_stats
                        .avg_placement
                        .partial_cmp(&b_stats.avg_placement)
                        .unwrap_or(std::cmp::Ordering::Equal)
                }
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
        });
    }

    /// Sort choices by tier (S first, D last).
    ///
    /// Heroes without stats are placed at the end.
    pub fn sort_by_tier(&mut self) {
        self.choices.sort_by(|a, b| {
            match (&a.stats, &b.stats) {
                (Some(a_stats), Some(b_stats)) => {
                    // Lower tier number is better (1=S is best)
                    a_stats.tier.cmp(&b_stats.tier)
                }
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
        });
    }

    /// Clear all state (for game end).
    ///
    /// This fully resets the viewmodel, clearing choices, guides, and all state.
    /// Called when a game ends, not when hero is selected.
    pub fn clear(&mut self) {
        self.choices.clear();
        self.loading_state = LoadingState::Idle;
        self.error_message = None;
        self.visible = false;
        self.hero_selected_pending = false;
        self.selected_hero_index = None;
    }

    /// Hide the panel without clearing data.
    pub fn hide(&mut self) {
        self.visible = false;
    }

    /// Show the panel.
    pub fn show(&mut self) {
        self.visible = true;
    }

    /// Get DBF IDs for API request.
    ///
    /// Returns only choices that have resolved DBF IDs.
    pub fn get_dbf_ids(&self) -> Vec<i32> {
        self.choices.iter().filter_map(|c| c.dbf_id).collect()
    }

    /// Check if any choices have stats.
    pub fn has_stats(&self) -> bool {
        self.choices.iter().any(|c| c.stats.is_some())
    }

    /// Check if any choices have guides.
    pub fn has_guides(&self) -> bool {
        self.choices.iter().any(|c| c.guide.is_some())
    }

    /// Check if any choices have info (stats or guides).
    pub fn has_info(&self) -> bool {
        self.choices.iter().any(|c| c.has_info())
    }

    /// Get number of choices.
    pub fn choice_count(&self) -> usize {
        self.choices.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_hero_choice(entity_id: EntityId, card_id: &str, name: &str) -> HeroChoice {
        HeroChoice {
            entity_id,
            card_id: card_id.to_string(),
            name: name.to_string(),
        }
    }

    fn make_stats(tier: i32, avg_placement: f64, pick_rate: f64) -> HeroStatsDisplay {
        HeroStatsDisplay::new(tier, avg_placement, pick_rate)
    }

    #[test]
    fn test_hero_stats_display_tier_letter() {
        assert_eq!(make_stats(1, 3.0, 10.0).tier_letter(), 'S');
        assert_eq!(make_stats(2, 3.5, 15.0).tier_letter(), 'A');
        assert_eq!(make_stats(3, 4.0, 12.0).tier_letter(), 'B');
        assert_eq!(make_stats(4, 4.5, 8.0).tier_letter(), 'C');
        assert_eq!(make_stats(5, 5.0, 5.0).tier_letter(), 'D');
        assert_eq!(make_stats(99, 6.0, 2.0).tier_letter(), 'D'); // Out of range defaults to D
    }

    #[test]
    fn test_hero_stats_display_css_class() {
        assert_eq!(make_stats(1, 3.0, 10.0).tier_css_class(), "tier-s");
        assert_eq!(make_stats(2, 3.5, 15.0).tier_css_class(), "tier-a");
        assert_eq!(make_stats(3, 4.0, 12.0).tier_css_class(), "tier-b");
        assert_eq!(make_stats(4, 4.5, 8.0).tier_css_class(), "tier-c");
        assert_eq!(make_stats(5, 5.0, 5.0).tier_css_class(), "tier-d");
    }

    #[test]
    fn test_hero_stats_display_formatting() {
        let stats = make_stats(2, 4.256, 15.34);
        assert_eq!(stats.avg_placement_str(), "4.26");
        assert_eq!(stats.pick_rate_str(), "15.3%");
    }

    #[test]
    fn test_viewmodel_new() {
        let vm = HeroPickingViewModel::new();
        assert!(vm.choices().is_empty());
        assert_eq!(vm.loading_state(), LoadingState::Idle);
        assert!(!vm.is_visible());
        assert!(!vm.is_loading());
        assert!(!vm.has_error());
    }

    #[test]
    fn test_viewmodel_set_choices() {
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![
            make_hero_choice(10, "TB_BaconShop_HERO_01", "Millhouse"),
            make_hero_choice(11, "TB_BaconShop_HERO_02", "Patches"),
        ];

        vm.set_choices(choices);

        assert_eq!(vm.choice_count(), 2);
        assert!(vm.is_visible());
        assert!(vm.is_loading());
        assert!(!vm.has_error());
        assert_eq!(vm.choices()[0].name, "Millhouse");
        assert_eq!(vm.choices()[1].name, "Patches");
    }

    #[test]
    fn test_viewmodel_resolve_dbf_ids() {
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![
            make_hero_choice(10, "TB_BaconShop_HERO_01", "Millhouse"),
            make_hero_choice(11, "TB_BaconShop_HERO_02", "Patches"),
        ];
        vm.set_choices(choices);

        // Simulate card database lookup
        vm.resolve_dbf_ids(|card_id| match card_id {
            "TB_BaconShop_HERO_01" => Some(56550),
            "TB_BaconShop_HERO_02" => Some(56551),
            _ => None,
        });

        assert_eq!(vm.choices()[0].dbf_id, Some(56550));
        assert_eq!(vm.choices()[1].dbf_id, Some(56551));
    }

    #[test]
    fn test_viewmodel_set_stats() {
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![
            make_hero_choice(10, "TB_BaconShop_HERO_01", "Millhouse"),
            make_hero_choice(11, "TB_BaconShop_HERO_02", "Patches"),
        ];
        vm.set_choices(choices);
        vm.resolve_dbf_ids(|card_id| match card_id {
            "TB_BaconShop_HERO_01" => Some(56550),
            "TB_BaconShop_HERO_02" => Some(56551),
            _ => None,
        });

        let stats = vec![
            (56550, make_stats(2, 4.2, 12.5)),
            (56551, make_stats(1, 3.8, 18.0)),
        ];
        vm.set_stats(stats);

        assert!(vm.is_loaded());
        assert!(vm.has_stats());
        assert_eq!(vm.choices()[0].stats.as_ref().unwrap().tier, 2);
        assert_eq!(vm.choices()[1].stats.as_ref().unwrap().tier, 1);
    }

    #[test]
    fn test_viewmodel_set_error() {
        let mut vm = HeroPickingViewModel::new();
        vm.set_choices(vec![make_hero_choice(10, "HERO_01", "Test")]);

        vm.set_error("API unavailable".to_string());

        assert!(vm.has_error());
        assert_eq!(vm.error_message(), Some("API unavailable"));
        assert_eq!(vm.loading_state(), LoadingState::Error);
    }

    #[test]
    fn test_viewmodel_sort_by_placement() {
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![
            make_hero_choice(10, "HERO_A", "Hero A"),
            make_hero_choice(11, "HERO_B", "Hero B"),
            make_hero_choice(12, "HERO_C", "Hero C"),
        ];
        vm.set_choices(choices);
        vm.resolve_dbf_ids(|card_id| match card_id {
            "HERO_A" => Some(1),
            "HERO_B" => Some(2),
            "HERO_C" => Some(3),
            _ => None,
        });
        vm.set_stats(vec![
            (1, make_stats(3, 4.5, 10.0)), // Worst placement
            (2, make_stats(1, 3.2, 20.0)), // Best placement
            (3, make_stats(2, 4.0, 15.0)), // Middle
        ]);

        vm.sort_by_placement();

        assert_eq!(vm.choices()[0].name, "Hero B"); // 3.2
        assert_eq!(vm.choices()[1].name, "Hero C"); // 4.0
        assert_eq!(vm.choices()[2].name, "Hero A"); // 4.5
    }

    #[test]
    fn test_viewmodel_sort_by_tier() {
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![
            make_hero_choice(10, "HERO_A", "Hero A"),
            make_hero_choice(11, "HERO_B", "Hero B"),
            make_hero_choice(12, "HERO_C", "Hero C"),
        ];
        vm.set_choices(choices);
        vm.resolve_dbf_ids(|card_id| match card_id {
            "HERO_A" => Some(1),
            "HERO_B" => Some(2),
            "HERO_C" => Some(3),
            _ => None,
        });
        vm.set_stats(vec![
            (1, make_stats(3, 4.5, 10.0)), // B tier
            (2, make_stats(1, 3.2, 20.0)), // S tier
            (3, make_stats(2, 4.0, 15.0)), // A tier
        ]);

        vm.sort_by_tier();

        assert_eq!(vm.choices()[0].name, "Hero B"); // S tier (1)
        assert_eq!(vm.choices()[1].name, "Hero C"); // A tier (2)
        assert_eq!(vm.choices()[2].name, "Hero A"); // B tier (3)
    }

    #[test]
    fn test_viewmodel_sort_with_missing_stats() {
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![
            make_hero_choice(10, "HERO_A", "Hero A"),
            make_hero_choice(11, "HERO_B", "Hero B"),
            make_hero_choice(12, "HERO_C", "Hero C"),
        ];
        vm.set_choices(choices);
        vm.resolve_dbf_ids(|card_id| match card_id {
            "HERO_A" => Some(1),
            "HERO_B" => Some(2),
            "HERO_C" => Some(3),
            _ => None,
        });
        // Only set stats for Hero B
        vm.set_stats(vec![(2, make_stats(1, 3.2, 20.0))]);

        vm.sort_by_placement();

        // Hero with stats comes first, others at end
        assert_eq!(vm.choices()[0].name, "Hero B");
        // Others maintain relative order (both have no stats)
        assert!(vm.choices()[1].stats.is_none());
        assert!(vm.choices()[2].stats.is_none());
    }

    #[test]
    fn test_viewmodel_clear() {
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![make_hero_choice(10, "HERO_01", "Test")];
        vm.set_choices(choices);
        vm.set_stats(vec![]);

        vm.clear();

        assert!(vm.choices().is_empty());
        assert_eq!(vm.loading_state(), LoadingState::Idle);
        assert!(!vm.is_visible());
        assert!(vm.error_message().is_none());
    }

    #[test]
    fn test_viewmodel_visibility() {
        let mut vm = HeroPickingViewModel::new();
        assert!(!vm.is_visible());

        vm.show();
        assert!(vm.is_visible());

        vm.hide();
        assert!(!vm.is_visible());

        // set_choices should make it visible
        vm.set_choices(vec![make_hero_choice(10, "HERO_01", "Test")]);
        assert!(vm.is_visible());
    }

    #[test]
    fn test_viewmodel_get_dbf_ids() {
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![
            make_hero_choice(10, "HERO_A", "Hero A"),
            make_hero_choice(11, "HERO_B", "Hero B"),
            make_hero_choice(12, "HERO_C", "Hero C"),
        ];
        vm.set_choices(choices);
        vm.resolve_dbf_ids(|card_id| match card_id {
            "HERO_A" => Some(100),
            "HERO_B" => Some(200),
            // HERO_C not resolved
            _ => None,
        });

        let dbf_ids = vm.get_dbf_ids();
        assert_eq!(dbf_ids.len(), 2);
        assert!(dbf_ids.contains(&100));
        assert!(dbf_ids.contains(&200));
    }

    #[test]
    fn test_hero_choice_display_builder() {
        let choice = HeroChoiceDisplay::new(
            42,
            "TB_BaconShop_HERO_01".to_string(),
            "Millhouse".to_string(),
        )
        .with_dbf_id(56550)
        .with_stats(make_stats(1, 3.5, 15.0));

        assert_eq!(choice.entity_id, 42);
        assert_eq!(choice.card_id, "TB_BaconShop_HERO_01");
        assert_eq!(choice.name, "Millhouse");
        assert_eq!(choice.dbf_id, Some(56550));
        assert!(choice.stats.is_some());
        assert_eq!(choice.stats.unwrap().tier, 1);
    }

    #[test]
    fn test_loading_state_default() {
        assert_eq!(LoadingState::default(), LoadingState::Idle);
    }

    #[test]
    fn test_hero_selected_pending_catchup_mode() {
        // Simulates catchup mode: hero selected while still loading
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![
            make_hero_choice(10, "HERO_A", "Hero A"),
            make_hero_choice(11, "HERO_B", "Hero B"),
        ];
        vm.set_choices(choices);
        vm.resolve_dbf_ids(|card_id| match card_id {
            "HERO_A" => Some(100),
            "HERO_B" => Some(200),
            _ => None,
        });

        // Panel is visible and loading
        assert!(vm.is_visible());
        assert!(vm.is_loading());
        assert!(!vm.is_hero_selected_pending());

        // HeroSelected fires before API response (catchup mode)
        // Use the new method that takes card_id
        vm.on_hero_selected_pending("HERO_A");
        assert!(vm.is_hero_selected_pending());
        assert!(vm.is_visible()); // Still visible - waiting for API

        // API response arrives (guides without stats)
        let guides = vec![
            (100, "Guide for Hero A".to_string()),
            (200, "Guide for Hero B".to_string()),
        ];
        vm.set_guides(guides);

        // Panel remains visible - visibility controlled by control bar
        assert!(vm.is_visible());
        assert!(!vm.is_hero_selected_pending());
        assert!(vm.is_loaded());
        // Only selected hero's guide should be kept
        assert!(vm.has_guides());
        assert_eq!(vm.choice_count(), 1); // Filtered to selected hero
        assert_eq!(vm.choices()[0].card_id, "HERO_A");
    }

    #[test]
    fn test_hero_selected_pending_with_stats() {
        // Same scenario but with stats instead of guides
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![make_hero_choice(10, "HERO_A", "Hero A")];
        vm.set_choices(choices);
        vm.resolve_dbf_ids(|_| Some(100));

        vm.on_hero_selected_pending("HERO_A");
        assert!(vm.is_visible());

        vm.set_stats(vec![(100, make_stats(2, 4.0, 15.0))]);

        // Panel remains visible - visibility controlled by control bar
        assert!(vm.is_visible());
        assert!(!vm.is_hero_selected_pending());
    }

    #[test]
    fn test_on_hero_selected_normal_flow() {
        // Normal flow: hero selected AFTER stats loaded
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![
            make_hero_choice(10, "HERO_A", "Hero A"),
            make_hero_choice(11, "HERO_B", "Hero B"),
        ];
        vm.set_choices(choices);
        vm.resolve_dbf_ids(|card_id| match card_id {
            "HERO_A" => Some(100),
            "HERO_B" => Some(200),
            _ => None,
        });

        // Stats arrive first
        vm.set_stats(vec![
            (100, make_stats(2, 4.0, 15.0)),
            (200, make_stats(1, 3.5, 20.0)),
        ]);
        assert!(vm.is_visible());
        assert_eq!(vm.choice_count(), 2);

        // Hero selected - should filter to selected hero
        assert!(vm.on_hero_selected("HERO_B"));
        assert!(vm.is_visible()); // Still visible (controlled by control bar)
        assert_eq!(vm.choice_count(), 1); // Filtered to selected hero
        assert_eq!(vm.choices()[0].card_id, "HERO_B");
        assert!(vm.is_hero_selected());
    }

    #[test]
    fn test_on_hero_selected_not_found() {
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![make_hero_choice(10, "HERO_A", "Hero A")];
        vm.set_choices(choices);

        // Try to select a hero that doesn't exist
        assert!(!vm.on_hero_selected("HERO_NONEXISTENT"));
        // State should remain unchanged
        assert_eq!(vm.choice_count(), 1);
    }

    #[test]
    fn test_selected_hero_accessor() {
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![
            make_hero_choice(10, "HERO_A", "Hero A"),
            make_hero_choice(11, "HERO_B", "Hero B"),
        ];
        vm.set_choices(choices);

        // Before selection
        assert!(!vm.is_hero_selected());
        assert!(vm.selected_hero().is_none());

        // After selection
        vm.on_hero_selected("HERO_A");
        assert!(vm.is_hero_selected());
        let selected = vm.selected_hero().unwrap();
        assert_eq!(selected.card_id, "HERO_A");
        assert_eq!(selected.name, "Hero A");
    }

    #[test]
    fn test_clear_on_game_end() {
        // Game end should fully clear the panel
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![make_hero_choice(10, "HERO_A", "Hero A")];
        vm.set_choices(choices);
        vm.resolve_dbf_ids(|_| Some(100));
        vm.set_stats(vec![(100, make_stats(2, 4.0, 15.0))]);

        // Simulate hero selection
        vm.on_hero_selected("HERO_A");
        assert!(vm.is_visible());
        assert!(vm.is_hero_selected());

        // Game ends - clear is called
        vm.clear();
        assert!(!vm.is_visible());
        assert!(!vm.is_hero_selected());
        assert!(vm.choices().is_empty());
    }

    #[test]
    fn test_clear_resets_hero_selected_pending() {
        let mut vm = HeroPickingViewModel::new();
        let choices = vec![make_hero_choice(10, "HERO_A", "Hero A")];
        vm.set_choices(choices);
        vm.mark_hero_selected();
        assert!(vm.is_hero_selected_pending());

        vm.clear();
        assert!(!vm.is_hero_selected_pending());
    }
}
