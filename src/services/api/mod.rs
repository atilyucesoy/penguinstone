//! HSReplay/Tier7 API integration.
//!
//! This module provides HTTP client infrastructure and API wrappers
//! for fetching Battlegrounds statistics from HSReplay.net.

pub mod auth;
pub mod client;
pub mod hsreplay;

pub use auth::{AuthToken, OAuthData, TokenData, TrialData};
pub use client::ApiClient;
pub use hsreplay::HSReplayClient;
