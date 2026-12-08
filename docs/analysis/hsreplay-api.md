# HSReplay/Tier7 API Integration Analysis

This document details the HSReplay.net and Tier7 API integration used by HDT for Battlegrounds statistics and features.

## Authentication

### OAuth Configuration

```
Client ID:        jIpNwuUWLFI6S3oeQkO3xlW6UCnfogw1IpAbFXqq
Twitch Ext ID:    apwln3g3ia45kk690tzabfp525h9e1
Success URL:      https://hsdecktracker.net/hsreplaynet/oauth_success/
Error URL:        https://hsdecktracker.net/hsreplaynet/oauth_error/
Callback Ports:   17781-17789 (local listener)
Scope:            FullAccess
```

### OAuth Flow

```
1. User clicks "Login with HSReplay"
       │
       ▼
2. OAuthClient.GetAuthenticationUrl() generates URL
       │
       ▼
3. Browser opens to HSReplay.net authorization page
       │
       ▼
4. User authorizes application
       │
       ▼
5. Callback received on local listener (port 17781-17789)
       │
       ▼
6. Authorization code exchanged for access token
       │
       ▼
7. Token stored to 'hsreplay_oauth' file
       │
       ▼
8. Upload token claimed if not already claimed
```

### Token Data Structure

```rust
struct OAuthData {
    code: Option<String>,
    redirect_url: Option<String>,
    token_data: Option<TokenData>,
    token_data_created_at: Option<DateTime>,
    twitch_users: Option<Vec<TwitchAccount>>,
    account: Option<User>,
}

struct TokenData {
    access_token: String,
    refresh_token: String,
    expires_in: i64,  // seconds
    token_type: String,
}
```

### Token Refresh

```rust
fn is_token_expired(data: &OAuthData) -> bool {
    let elapsed = DateTime::now() - data.token_data_created_at;
    elapsed.total_seconds() >= data.token_data.expires_in
}

async fn refresh_token(client: &OAuthClient, data: &mut OAuthData) -> Result<()> {
    if let Some(refresh_token) = &data.token_data.refresh_token {
        data.token_data = client.refresh_token(refresh_token).await?;
        data.token_data_created_at = DateTime::now();
    }
    Ok(())
}
```

### Upload Token (Non-OAuth)

For anonymous replay uploads:

```
API Key: 089b2bc6-3c26-4aab-adbe-bcfd5bb48671
```

---

## API Endpoints

### Public Endpoints (No Auth Required)

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/v1/live/secrets/` | GET | Live secrets data |
| `/api/v1/live/legal_cards/` | GET | Legal cards for format |
| `/api/v1/battlegrounds/hero_guides/?game_language={lang}` | GET | BG hero guides |
| `/api/v1/battlegrounds/quest_guides/?game_language={lang}` | GET | BG quest guides |
| `/api/v1/battlegrounds/trinket_guides/?game_language={lang}` | GET | BG trinket guides |
| `/api/v1/battlegrounds/anomaly_guides/?game_language={lang}` | GET | BG anomaly guides |

### Tier7 Premium Endpoints (Auth Required)

These require OAuth token OR Trial token in `X-Trial-Token` header:

| Feature | API Method |
|---------|-----------|
| Hero Pick Stats (Solo) | `Client.GetTier7HeroPickStats(token, params)` |
| Hero Pick Stats (Duos) | `Client.GetTier7DuosHeroPickStats(token, params)` |
| Quest Pick Stats | `Client.GetTier7QuestPickStats(token, params)` |
| Trinket Pick Stats | `Client.GetTier7TrinketPickStats(token, params)` |
| Comp Stats | `Client.GetTier7CompStats(token, params)` |
| Comps Guides (Premium) | `Client.GetTier7CompsGuides(token, language, races)` |
| All-Time BGs MMR | `Client.GetAllTimeBGsMMR(accountHi, accountLo)` |

### Authenticated POST Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/v1/battlegrounds/inspiration/` | POST | Board inspiration |
| Collection Upload | POST | Upload collection |
| Twitch Update | POST | Streaming integration |
| Hero Pick Feedback | POST | User feedback |
| Trinket Feedback | POST | User feedback |

### Trial System Endpoints

| Purpose | Method |
|---------|--------|
| Get Trial Status | `Client.GetPlayerTrialStatus("tier7-overlay", accountHi, accountLo)` |
| Activate Trial | `Client.ActivatePlayerTrial("tier7-overlay", accountHi, accountLo)` |

---

## Request/Response Formats

### Hero Pick Stats Request

```rust
struct BattlegroundsHeroPickStatsParams {
    hero_dbf_ids: Vec<i32>,           // Offered hero DBF IDs
    battlegrounds_races: Vec<i32>,    // Available minion types
    anomaly_dbf_id: Option<i32>,      // Current anomaly
    language_code: String,            // e.g., "enUS"
    battlegrounds_rating: Option<i32>, // Player's BG rating
    is_reroll: bool,                  // Whether heroes were re-rolled
}
```

### Quest Pick Stats Request

```rust
struct BattlegroundsQuestPickParams {
    hero_dbf_id: i32,                 // Player's hero
    hero_power_dbf_ids: Vec<i32>,     // Past hero powers
    turn: i32,                        // Current turn
    minion_types: Vec<i32>,           // Available races
    anomaly_dbf_id: Option<i32>,      // Current anomaly
    offered_rewards: Vec<OfferedReward>,
    language_code: String,
    game_type: i32,                   // BnetGameType enum
    battlegrounds_rating: Option<i32>,
}
```

### Inspiration API Request

```rust
struct InspirationApiRequest {
    minion_types: Vec<Race>,          // Available races
    key_card_dbf_ids: Vec<i32>,       // Key minion DBF IDs
    game_type: i32,                   // BnetGameType
    lineup_dbf_ids: Vec<i32>,         // Current board minions
}
```

### Inspiration API Response

```rust
struct InspirationApiResponse {
    data: InspirationData,
}

struct InspirationData {
    lineups: Vec<ExampleGame>,
}

struct ExampleGame {
    hero_dbf_id: i32,
    starting_hero_power: i32,
    final_lineup: Vec<ExampleMinion>,
}

struct ExampleMinion {
    minion_dbf_id: i32,
    zone_position: i32,
    attack: i32,
    health: i32,
    premium: bool,          // Golden
    divine_shield: bool,
    taunt: bool,
    venomous: bool,
    poison: bool,
    reborn: bool,
    windfury: bool,
    deathrattle: bool,
}
```

### Guide Response Format

```rust
struct BattlegroundsHeroGuide {
    id: i32,
    hero: i32,                        // Hero DBF ID
    published_guide: String,          // Markdown content
    last_updated: Option<DateTime>,
    favorable_tribes: Vec<i32>,       // Race DBF IDs
    hidden: bool,
    published_guide_length: i32,
    ready: bool,
    buddy_guide: String,              // Hero-specific
}
```

---

## Caching

### In-Memory Cache

```rust
struct CacheObj {
    created: DateTime,
    data: Box<dyn Any>,
}

impl CacheObj {
    fn is_valid(&self) -> bool {
        (DateTime::now() - self.created).total_seconds() < 5.0  // 5 second TTL
    }
}

static CACHE: Lazy<Mutex<HashMap<String, CacheObj>>> = Lazy::new(|| {
    Mutex::new(HashMap::new())
});
```

### File-Based Cache

```rust
struct JsonCache<T> {
    file_name: String,
    data_dir: PathBuf,
}

impl<T: Serialize + DeserializeOwned> JsonCache<T> {
    fn cache_path(&self) -> PathBuf {
        self.data_dir.join(&self.file_name)
    }
    
    async fn load(&self) -> Option<T> {
        let content = fs::read_to_string(self.cache_path()).ok()?;
        serde_json::from_str(&content).ok()
    }
    
    async fn save(&self, data: &T) -> Result<()> {
        let content = serde_json::to_string(data)?;
        fs::write(self.cache_path(), content)?;
        Ok(())
    }
}
```

### Persistent Storage

| File | Contents |
|------|----------|
| `hsreplay_oauth` | OAuth tokens (encrypted) |
| `tier7_trial` | Trial token + game ID |
| Various JSON | Cached API responses |

---

## Rate Limiting

HDT doesn't implement explicit rate limiting but uses several patterns to prevent excessive requests:

### Request Deduplication

```rust
if self.is_updating_account {
    // Skip duplicate update
    return;
}
```

### Semaphore for Sequential Requests

```rust
let _permit = self.update_semaphore.acquire().await;
// Only one request at a time
self.update_comp_guides().await;
```

### Latch Pattern for Concurrent Updates

```rust
let latch_value = self.latch.fetch_add(1, Ordering::SeqCst) + 1;
// ... make request ...
if latch_value != self.latch.load(Ordering::SeqCst) {
    return;  // Another request superseded this one
}
```

### Trial Token Reuse

```rust
fn get_or_reuse_trial_token(game_id: u32) -> Option<String> {
    let current = load_trial_data();
    if current.game_id == game_id {
        return Some(current.token);  // Reuse for same game
    }
    // Request new token
    activate_trial(game_id)
}
```

---

## Tier7 vs HSReplay

### HSReplay.net (General)

- **Purpose:** Replay storage, deck statistics, meta analysis
- **Auth:** Upload token (anonymous) or OAuth (account-linked)
- **Base URL:** `https://hsreplay.net/api/v1/*`

**Free Features:**
- Replay upload and viewing
- Basic deck statistics
- BG guides (hero, quest, trinket, anomaly)
- Comp guides (basic version)

### Tier7 (Premium BG)

- **Purpose:** Premium Battlegrounds analytics
- **Auth:** OAuth with `IsTier7` flag OR Trial token
- **Subscription Check:** `account.is_tier7`

**Premium Features:**
- Hero pick statistics (MMR-adjusted)
- Quest pick recommendations
- Trinket pick recommendations
- Composition statistics
- Premium comp guides (tiered: S/A/B/C/D)
- Board inspiration
- All-time MMR tracking

### Trial System

```rust
const TRIAL_NAME: &str = "tier7-overlay";

struct TrialData {
    token: String,
    game_id: u32,
    remaining_trials: i32,
    hours_until_reset: f32,
}

async fn activate_trial(account_hi: u64, account_lo: u64, game_id: u32) -> Result<TrialData> {
    let response = client
        .activate_player_trial(TRIAL_NAME, account_hi, account_lo)
        .await?;
    
    // Store token for game session
    save_trial_data(TrialData {
        token: response.token,
        game_id,
        remaining_trials: response.remaining,
        hours_until_reset: response.reset_hours,
    });
    
    Ok(response)
}
```

### Feature Access Matrix

| Feature | HSReplay Free | Tier7 Premium | Tier7 Trial |
|---------|---------------|---------------|-------------|
| Replay Upload | Yes | Yes | N/A |
| BG Guides | Yes | Yes | Yes |
| Comp Guides (Basic) | Yes | Yes | Yes |
| Comp Guides (Tiered) | No | Yes | Yes |
| Hero Pick Stats | No | Yes | Yes |
| Quest Pick Stats | No | Yes | Yes |
| Trinket Pick Stats | No | Yes | Yes |
| Comp Stats | No | Yes | Yes |
| Board Inspiration | No | Yes | Yes |
| All-Time MMR | No | Yes | No |

---

## Implementation for Linux

### Required Components

1. **OAuth Client**
   - Local HTTP server for callback (ports 17781-17789)
   - Token storage (encrypted file)
   - Token refresh logic

2. **API Client**
   - HTTP client (reqwest)
   - JSON serialization (serde)
   - Error handling

3. **Caching Layer**
   - In-memory cache with TTL
   - File-based persistent cache

### Rust Implementation Sketch

```rust
use reqwest::Client;
use serde::{Deserialize, Serialize};

pub struct HSReplayClient {
    client: Client,
    oauth_data: Option<OAuthData>,
    trial_data: Option<TrialData>,
}

impl HSReplayClient {
    pub async fn get_hero_guides(&self, language: &str) -> Result<Vec<HeroGuide>> {
        let url = format!(
            "https://hsreplay.net/api/v1/battlegrounds/hero_guides/?game_language={}",
            language
        );
        let response = self.client.get(&url).send().await?;
        Ok(response.json().await?)
    }
    
    pub async fn get_hero_pick_stats(
        &self,
        params: &HeroPickStatsParams,
    ) -> Result<HeroPickStatsResponse> {
        let token = self.get_auth_token().await?;
        // ... make authenticated request
    }
    
    async fn get_auth_token(&self) -> Result<String> {
        // Try OAuth token first
        if let Some(oauth) = &self.oauth_data {
            if !oauth.is_expired() {
                return Ok(oauth.access_token.clone());
            }
        }
        
        // Fall back to trial token
        if let Some(trial) = &self.trial_data {
            return Ok(trial.token.clone());
        }
        
        Err(Error::NotAuthenticated)
    }
}
```

### Key Files Reference

| File | Purpose |
|------|---------|
| `HsReplay/HSReplayNetOAuth.cs` | OAuth authentication |
| `HsReplay/ApiWrapper.cs` | Main API wrapper |
| `HsReplay/Tier7Trial.cs` | Trial management |
| `HsReplay/Account.cs` | Account state |
| `Controls/Overlay/Battlegrounds/Guides/*` | Guide ViewModels |
| `Controls/Overlay/Battlegrounds/Inspiration/*` | Inspiration API |
