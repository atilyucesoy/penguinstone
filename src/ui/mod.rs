//! GTK4 UI module for the Battlegrounds Tracker overlay system.
//!
//! This module provides:
//! - GTK4 application shell with GtkApplication lifecycle
//! - Wayland overlay window using gtk4-layer-shell
//! - Panel system for organizing UI components
//! - ViewModel infrastructure for cross-thread UI updates
//! - Message handler for routing UiCommand to components
//! - Centralized theme system for consistent styling

pub mod app;
pub mod composition_viewmodel;
pub mod constructed_overlay;
pub mod hero_picking_viewmodel;
pub mod hub;
pub mod layer;
pub mod user_layout;
pub mod zoom;
pub mod message_handler;
pub mod odds_viewmodel;
pub mod overlay;
pub mod panel;
pub mod panels;
pub mod preview;
pub mod theme;
pub mod viewmodel;

// Re-export main types
pub use app::BgTrackerApp;
pub use composition_viewmodel::{
    CompositionGuideDisplay, CompositionGuidesViewModel, CompositionLoadingState, TierGroup,
};
pub use hero_picking_viewmodel::{
    HeroChoiceDisplay, HeroPickingViewModel, HeroStatsDisplay, LoadingState,
};
pub use message_handler::UiMessageHandler;
pub use odds_viewmodel::OddsViewModel;
pub use overlay::{OverlayManager, OverlayWindow};
pub use panel::{Panel, PanelContainer, PanelPosition};
pub use panels::HeroPickingPanel;
pub use constructed_overlay::{ConstructedOverlaySuite, ConstructedUiAction};
pub use viewmodel::{
    CompositionCommand, ConstructedCommand, GameCommand, GameViewModel, HeroPickingCommand,
    OddsCommand, OpponentCommand, UiCommand, UiMessage, WindowCommand,
};
