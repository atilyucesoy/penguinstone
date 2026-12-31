//! PenguinStone — Unified Native Linux Hearthstone & Battlegrounds Tracker
//!
//! A native Linux Rust + GTK4 overlay tracking both Hearthstone Battlegrounds
//! and Constructed (Standard, Wild, Twist, Arena) with automatic mode switching.

pub mod constructed;
pub mod controller;
pub mod core;
pub mod data;
pub mod i18n;
pub mod services;
pub mod ui;
pub mod utils;

// Re-export commonly used types
pub use constructed::{ConstructedSnapshot, ConstructedTracker};
pub use controller::{GameController, StateChange};
pub use core::entity::{Entity, EntityManager};
pub use core::game_state::{BgPhase, GameState};
pub use core::game_tag::GameTag;
pub use core::mode::GameMode;
pub use data::cards::{CardDatabase, CardInfo};
pub use data::config::Config;
pub use services::log_parser::{LogEvent, LogParser};
pub use services::log_watcher::LogWatcher;
pub use services::window_detector::{WindowDetector, WindowDetectorEvent};
