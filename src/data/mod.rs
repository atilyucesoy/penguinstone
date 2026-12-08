//! Data management modules for card database, game data, and configuration.

pub mod cards;
pub mod config;

pub use cards::{CardDatabase, CardInfo};
pub use config::Config;
