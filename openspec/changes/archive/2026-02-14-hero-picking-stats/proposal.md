## Why

Phase 3 requires fetching and displaying HSReplay/Tier7 statistics to help players make better decisions during Battlegrounds games. The hero selection phase is critical - choosing the right hero can significantly impact game outcome. Currently, the tracker shows turn count but provides no decision-making assistance during hero picks.

## What Changes

- Add HTTP client infrastructure with retry logic, rate limiting, and caching
- Integrate with HSReplay/Tier7 API for hero statistics (premium Tier7 endpoints)
- Display hero tier ratings (S/A/B/C/D), average placement, and pick rate during hero selection
- Support both OAuth authentication (Tier7 Premium) and Trial tokens (free users)
- Detect hero selection phase from log parsing and trigger API calls
- Create a new overlay panel that shows hero recommendations when choices are offered

## Capabilities

### New Capabilities

- `hsreplay-api-client`: HTTP client wrapper for HSReplay/Tier7 API with authentication (OAuth + Trial tokens), retry logic, rate limiting, and caching
- `hero-pick-detection`: Log parser enhancements to detect when hero choices are offered, extract offered hero DBF IDs, and identify hero selection completion
- `hero-picking-panel`: GTK4 overlay panel displaying hero stats with tier indicators, average placement, pick rate, and visual ranking

### Modified Capabilities

(none - these are all new capabilities building on existing Phase 2 infrastructure)

## Impact

**Code Changes:**
- New `src/services/api/` module for HTTP client and API wrappers
- New `src/services/api/hsreplay.rs` for HSReplay/Tier7 client
- Enhanced `src/services/log_parser.rs` for hero choice detection
- New `src/ui/panels/hero_picking.rs` for the hero picking panel
- New `src/viewmodels/hero_picking.rs` for panel state management
- Updated `src/main.rs` to wire up new components

**Dependencies:**
- `reqwest` with TLS and JSON features for HTTP requests
- `serde` / `serde_json` for API request/response serialization

**APIs:**
- HSReplay Tier7 endpoint: `GetTier7HeroPickStats` (POST with hero_dbf_ids, battlegrounds_races, anomaly_dbf_id, language_code, battlegrounds_rating, is_reroll)
- Public fallback: `/api/v1/battlegrounds/hero_guides/` for basic guide text (no stats)

**Systems:**
- XDG data directory for OAuth token and trial token persistence
- In-memory cache with 5-second TTL for repeated API calls within same hero selection
