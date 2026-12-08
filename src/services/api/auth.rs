//! OAuth and trial token authentication for HSReplay/Tier7 API.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tracing::{debug, info, warn};

/// OAuth token data from HSReplay.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenData {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in: i64,
    pub token_type: String,
}

/// Full OAuth data including token and account info.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthData {
    pub token_data: Option<TokenData>,
    pub token_data_created_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub is_tier7: bool,
    pub account_hi: Option<u64>,
    pub account_lo: Option<u64>,
}

impl OAuthData {
    /// Check if the OAuth token is expired.
    pub fn is_expired(&self) -> bool {
        match (&self.token_data, self.token_data_created_at) {
            (Some(token), Some(created_at)) => {
                let expires_at = created_at + Duration::seconds(token.expires_in);
                // Consider expired 5 minutes before actual expiry for safety
                let buffer = Duration::minutes(5);
                Utc::now() >= expires_at - buffer
            }
            _ => true,
        }
    }

    /// Get the access token if valid.
    pub fn access_token(&self) -> Option<&str> {
        if self.is_expired() {
            None
        } else {
            self.token_data.as_ref().map(|t| t.access_token.as_str())
        }
    }

    /// Check if this account has Tier7 Premium access.
    pub fn has_tier7(&self) -> bool {
        !self.is_expired() && self.is_tier7
    }
}

/// Trial token data for non-premium users.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrialData {
    pub token: String,
    pub game_id: u32,
    #[serde(default)]
    pub remaining_trials: i32,
    #[serde(default)]
    pub hours_until_reset: f32,
}

impl TrialData {
    /// Check if this trial token is for the current game.
    pub fn is_for_game(&self, game_id: u32) -> bool {
        self.game_id == game_id
    }
}

/// Trial status response from API.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrialStatus {
    pub trials_remaining: i32,
    pub hours_until_reset: f32,
}

/// Combined authentication token (OAuth or Trial).
#[derive(Debug, Clone)]
pub enum AuthToken {
    /// OAuth Bearer token for Tier7 Premium users
    OAuth(String),
    /// Trial token for limited free access
    Trial(String),
    /// No authentication available
    None,
}

impl AuthToken {
    /// Check if authentication is available.
    pub fn is_authenticated(&self) -> bool {
        !matches!(self, AuthToken::None)
    }

    /// Get the token value if authenticated.
    pub fn token(&self) -> Option<&str> {
        match self {
            AuthToken::OAuth(t) | AuthToken::Trial(t) => Some(t),
            AuthToken::None => None,
        }
    }

    /// Check if this is an OAuth token (vs trial).
    pub fn is_oauth(&self) -> bool {
        matches!(self, AuthToken::OAuth(_))
    }
}

/// Authentication manager for HSReplay/Tier7.
pub struct AuthManager {
    data_dir: PathBuf,
    oauth_data: Option<OAuthData>,
    trial_data: Option<TrialData>,
    current_game_id: Option<u32>,
    /// Account IDs extracted from Power.log (for trial activation without OAuth).
    log_account_hi: Option<u64>,
    log_account_lo: Option<u64>,
}

impl AuthManager {
    /// Create a new auth manager using XDG data directory.
    pub fn new() -> Self {
        let data_dir = directories::ProjectDirs::from("net", "hsreplay", "battlegrounds-tracker")
            .map(|dirs| dirs.data_dir().to_path_buf())
            .unwrap_or_else(|| {
                // Fallback to ~/.local/share/battlegrounds-tracker
                dirs::data_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("battlegrounds-tracker")
            });

        Self {
            data_dir,
            oauth_data: None,
            trial_data: None,
            current_game_id: None,
            log_account_hi: None,
            log_account_lo: None,
        }
    }

    /// Create auth manager with custom data directory (for testing).
    pub fn with_data_dir(data_dir: PathBuf) -> Self {
        Self {
            data_dir,
            oauth_data: None,
            trial_data: None,
            current_game_id: None,
            log_account_hi: None,
            log_account_lo: None,
        }
    }

    /// Load OAuth data from disk.
    pub fn load_oauth(&mut self) -> Option<&OAuthData> {
        if self.oauth_data.is_some() {
            return self.oauth_data.as_ref();
        }

        let path = self.data_dir.join("hsreplay_oauth.json");
        match std::fs::read_to_string(&path) {
            Ok(content) => match serde_json::from_str(&content) {
                Ok(data) => {
                    info!("Loaded OAuth data from {:?}", path);
                    self.oauth_data = Some(data);
                    self.oauth_data.as_ref()
                }
                Err(e) => {
                    warn!("Failed to parse OAuth data: {}", e);
                    None
                }
            },
            Err(e) => {
                debug!("No OAuth data found: {}", e);
                None
            }
        }
    }

    /// Save OAuth data to disk.
    pub fn save_oauth(&self, data: &OAuthData) -> Result<(), std::io::Error> {
        std::fs::create_dir_all(&self.data_dir)?;
        let path = self.data_dir.join("hsreplay_oauth.json");
        let content = serde_json::to_string_pretty(data)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(&path, content)?;
        info!("Saved OAuth data to {:?}", path);
        Ok(())
    }

    /// Load trial data from disk.
    pub fn load_trial(&mut self) -> Option<&TrialData> {
        if self.trial_data.is_some() {
            return self.trial_data.as_ref();
        }

        let path = self.data_dir.join("tier7_trial.json");
        match std::fs::read_to_string(&path) {
            Ok(content) => match serde_json::from_str(&content) {
                Ok(data) => {
                    debug!("Loaded trial data from {:?}", path);
                    self.trial_data = Some(data);
                    self.trial_data.as_ref()
                }
                Err(e) => {
                    warn!("Failed to parse trial data: {}", e);
                    None
                }
            },
            Err(e) => {
                debug!("No trial data found: {}", e);
                None
            }
        }
    }

    /// Save trial data to disk.
    pub fn save_trial(&mut self, data: TrialData) -> Result<(), std::io::Error> {
        std::fs::create_dir_all(&self.data_dir)?;
        let path = self.data_dir.join("tier7_trial.json");
        let content = serde_json::to_string_pretty(&data)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(&path, content)?;
        debug!("Saved trial data to {:?}", path);
        self.trial_data = Some(data);
        Ok(())
    }

    /// Set the current game ID for trial token reuse.
    pub fn set_game_id(&mut self, game_id: u32) {
        self.current_game_id = Some(game_id);
    }

    /// Clear the current game (e.g., game ended).
    pub fn clear_game(&mut self) {
        self.current_game_id = None;
    }

    /// Get the best available authentication token.
    pub fn get_token(&mut self) -> AuthToken {
        // Try OAuth first
        if let Some(oauth) = self.load_oauth()
            && let Some(token) = oauth.access_token()
        {
            return AuthToken::OAuth(token.to_string());
        }

        // Try existing trial token for current game
        if let Some(game_id) = self.current_game_id
            && let Some(trial) = self.load_trial()
            && trial.is_for_game(game_id)
        {
            return AuthToken::Trial(trial.token.clone());
        }

        AuthToken::None
    }

    /// Check if trial token can be reused for the given game.
    pub fn can_reuse_trial(&mut self, game_id: u32) -> Option<String> {
        if let Some(trial) = self.load_trial()
            && trial.is_for_game(game_id)
        {
            return Some(trial.token.clone());
        }
        None
    }

    /// Get the data directory path.
    pub fn data_dir(&self) -> &PathBuf {
        &self.data_dir
    }

    /// Check if we have Tier7 Premium access.
    pub fn has_tier7_premium(&mut self) -> bool {
        self.load_oauth()
            .map(|oauth| oauth.has_tier7())
            .unwrap_or(false)
    }

    /// Get account IDs for trial activation.
    ///
    /// Prefers account IDs extracted from Power.log (no OAuth needed),
    /// falls back to OAuth data if log-extracted IDs not available.
    pub fn account_ids(&mut self) -> Option<(u64, u64)> {
        // First try log-extracted account IDs (works without OAuth)
        if let (Some(hi), Some(lo)) = (self.log_account_hi, self.log_account_lo) {
            return Some((hi, lo));
        }

        // Fall back to OAuth data
        self.load_oauth()
            .and_then(|oauth| match (oauth.account_hi, oauth.account_lo) {
                (Some(hi), Some(lo)) => Some((hi, lo)),
                _ => None,
            })
    }

    /// Set account IDs extracted from Power.log.
    ///
    /// These IDs are used for trial token activation without requiring OAuth.
    /// Called when we parse a Player entity with GameAccountId from the log.
    pub fn set_account_ids_from_log(&mut self, hi: u64, lo: u64) {
        info!("Setting account IDs from Power.log: hi={}, lo={}", hi, lo);
        self.log_account_hi = Some(hi);
        self.log_account_lo = Some(lo);
    }

    /// Check if account IDs are available for trial activation.
    pub fn has_account_ids(&mut self) -> bool {
        self.account_ids().is_some()
    }
}

impl Default for AuthManager {
    fn default() -> Self {
        Self::new()
    }
}

// Helper for dirs crate fallback
mod dirs {
    use std::path::PathBuf;

    pub fn data_dir() -> Option<PathBuf> {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_oauth_data_expired_when_empty() {
        let data = OAuthData {
            token_data: None,
            token_data_created_at: None,
            is_tier7: false,
            account_hi: None,
            account_lo: None,
        };
        assert!(data.is_expired());
        assert!(data.access_token().is_none());
    }

    #[test]
    fn test_oauth_data_valid_token() {
        let data = OAuthData {
            token_data: Some(TokenData {
                access_token: "test_token".to_string(),
                refresh_token: Some("refresh".to_string()),
                expires_in: 3600,
                token_type: "Bearer".to_string(),
            }),
            token_data_created_at: Some(Utc::now()),
            is_tier7: true,
            account_hi: Some(123),
            account_lo: Some(456),
        };

        assert!(!data.is_expired());
        assert_eq!(data.access_token(), Some("test_token"));
        assert!(data.has_tier7());
    }

    #[test]
    fn test_oauth_data_expired_token() {
        let data = OAuthData {
            token_data: Some(TokenData {
                access_token: "test_token".to_string(),
                refresh_token: None,
                expires_in: 3600,
                token_type: "Bearer".to_string(),
            }),
            // Created 2 hours ago, expires after 1 hour
            token_data_created_at: Some(Utc::now() - Duration::hours(2)),
            is_tier7: true,
            account_hi: None,
            account_lo: None,
        };

        assert!(data.is_expired());
        assert!(data.access_token().is_none());
        assert!(!data.has_tier7()); // No access when expired
    }

    #[test]
    fn test_trial_data_game_check() {
        let trial = TrialData {
            token: "trial_token".to_string(),
            game_id: 12345,
            remaining_trials: 3,
            hours_until_reset: 24.0,
        };

        assert!(trial.is_for_game(12345));
        assert!(!trial.is_for_game(99999));
    }

    #[test]
    fn test_auth_token_variants() {
        let oauth = AuthToken::OAuth("oauth_token".to_string());
        assert!(oauth.is_authenticated());
        assert!(oauth.is_oauth());
        assert_eq!(oauth.token(), Some("oauth_token"));

        let trial = AuthToken::Trial("trial_token".to_string());
        assert!(trial.is_authenticated());
        assert!(!trial.is_oauth());
        assert_eq!(trial.token(), Some("trial_token"));

        let none = AuthToken::None;
        assert!(!none.is_authenticated());
        assert!(none.token().is_none());
    }

    #[test]
    fn test_auth_manager_creation() {
        let manager = AuthManager::new();
        assert!(
            manager
                .data_dir()
                .to_string_lossy()
                .contains("battlegrounds-tracker")
        );
    }

    #[test]
    fn test_auth_manager_game_id() {
        let mut manager = AuthManager::with_data_dir(PathBuf::from("/tmp/test"));
        assert!(manager.current_game_id.is_none());

        manager.set_game_id(12345);
        assert_eq!(manager.current_game_id, Some(12345));

        manager.clear_game();
        assert!(manager.current_game_id.is_none());
    }

    #[test]
    fn test_auth_manager_log_account_ids() {
        let mut manager = AuthManager::with_data_dir(PathBuf::from("/tmp/test"));

        // Initially no account IDs
        assert!(!manager.has_account_ids());
        assert!(manager.account_ids().is_none());

        // Set account IDs from Power.log
        manager.set_account_ids_from_log(144115198130930503, 15772034);

        // Now account IDs are available
        assert!(manager.has_account_ids());
        assert_eq!(manager.account_ids(), Some((144115198130930503, 15772034)));
    }

    #[test]
    fn test_auth_manager_log_ids_preferred_over_oauth() {
        let mut manager = AuthManager::with_data_dir(PathBuf::from("/tmp/test-nonexistent"));

        // No OAuth data available (path doesn't exist)
        assert!(manager.account_ids().is_none());

        // Set log-extracted account IDs
        manager.set_account_ids_from_log(111, 222);

        // Log IDs should be returned
        assert_eq!(manager.account_ids(), Some((111, 222)));
    }
}
