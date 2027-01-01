//! Services for external interactions.
//!
//! This module contains services for log file watching,
//! parsing, window detection, and API integrations.

pub mod api;
pub mod arena_stats;
pub mod arena_synergy;
pub mod bg_hero_stats;
pub mod bg_timewarped_shop;
pub mod bg_timewarped_stats;
pub mod card_art;
pub mod game_id;
pub mod game_launch;
pub mod hover_detector;
pub mod hs_memory;
pub mod hs_setup;
pub mod leaderboard;
pub mod minion_pool;
pub mod mmr;
pub mod log_parser;
pub mod log_watcher;
pub mod opponent_board;
pub mod sim_mapper;
pub mod session;
pub mod simulator;
pub mod updater;
pub mod window_detector;
pub mod x11_geometry;
