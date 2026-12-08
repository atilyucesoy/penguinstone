## Context

The Battlegrounds tracker (Phase 2 complete) currently displays a turn counter overlay during games. Phase 3 adds HSReplay/Tier7 API integration to provide statistical recommendations. The hero picking feature is the first and most impactful API-driven feature - it displays during the critical hero selection phase at game start.

**Current State:**
- GTK4 overlay with layer-shell positioning works correctly
- Log parser detects game phases including BEGIN_MULLIGAN (hero selection)
- ViewModel/Panel architecture established with TurnCounterPanel as reference
- No HTTP client or API integration exists

**Constraints:**
- Must work without Tier7 Premium subscription (trial tokens or graceful degradation)
- Cannot read game memory (races/anomaly must be detected from logs or omitted)
- Overlay must remain click-through and non-intrusive
- API calls must not block UI thread

## Goals / Non-Goals

**Goals:**
- Display hero tier/stats during hero selection phase
- Support Tier7 Premium (OAuth), Tier7 Trial (limited free uses), and fallback (basic guides)
- Cache API responses to avoid redundant requests within same selection
- Automatically show/hide hero panel based on game phase
- Provide actionable information (tier, avg placement, pick rate)

**Non-Goals:**
- Quest picking stats (separate openspec change)
- Trinket picking stats (separate openspec change)
- OAuth login UI (use command-line setup initially)
- MMR-filtered stats (requires player MMR detection - future enhancement)
- Available races parameter (requires memory reading - see open-issues.md)

## Decisions

### 1. HTTP Client: `reqwest` with tokio runtime

**Choice:** Use reqwest async client integrated with existing tokio runtime.

**Alternatives Considered:**
- `ureq` (sync) - Simpler but would require spawning blocking tasks
- `hyper` (low-level) - More control but excessive complexity for simple REST calls
- `surf` (async-std) - Would require different async runtime

**Rationale:** reqwest is the de-facto standard for async HTTP in Rust, works seamlessly with tokio (already used for log watching), and has excellent JSON support via serde integration.

### 2. Authentication Flow: OAuth token file + Trial fallback

**Choice:** Store OAuth token in XDG data directory as JSON file. Support trial token activation for non-subscribers.

**Flow:**
1. Check for existing OAuth token in `~/.local/share/battlegrounds-tracker/hsreplay_oauth.json`
2. If valid and not expired, use OAuth Bearer token
3. If no OAuth or not Tier7 Premium, try activating trial token
4. If no trial available, fall back to public hero guides endpoint (no stats)

**Alternatives Considered:**
- Keyring integration (libsecret) - More secure but adds complex dependency
- Environment variable - Less user-friendly, doesn't persist
- Always require Premium - Excludes free users

**Rationale:** File-based storage matches HDT's approach and is simple to implement. Trial system provides value to free users. Graceful fallback ensures feature works (with reduced functionality) for everyone.

### 3. Hero Detection: Parse ZONE_POSITION and ENTITY_ID for hero choices

**Choice:** Detect hero choices by monitoring FULL_ENTITY events with CARDTYPE=HERO during STEP=BEGIN_MULLIGAN phase.

**Detection Pattern:**
```
FULL_ENTITY - Creating ID=X CardID=HERO_xxxxx
  tag=CARDTYPE value=HERO
  tag=ZONE value=SETASIDE (or similar)
```

Offered heroes appear as entities with ZONE=SETASIDE during mulligan. Player's chosen hero transitions to ZONE=PLAY.

**Alternatives Considered:**
- Memory reading - Not portable to Linux
- Screen OCR - Unreliable and complex
- Hardcoded timing - Fragile

**Rationale:** Log-based detection is consistent with Phase 1/2 approach and reliably captures hero choices as they're presented to the player.

### 4. Panel Architecture: Separate HeroPickingPanel similar to TurnCounterPanel

**Choice:** Create `HeroPickingPanel` implementing the existing `Panel` trait with `HeroPickingViewModel` for state.

**UI Layout:**
```
+---------------------------+
| Hero Picking              |
+---------------------------+
| [S] Millhouse    3.2 avg  |
| [A] Rafaam       3.8 avg  |
| [B] Patchwerk    4.1 avg  |
| [C] George       4.5 avg  |
+---------------------------+
```

**Alternatives Considered:**
- Integrate into existing overlay - Would clutter single panel
- Separate floating window - Inconsistent with overlay approach
- Toast notification style - Not enough space for detailed stats

**Rationale:** Panel-based architecture is proven from Phase 2. Each panel is independently shown/hidden based on game state. Hero panel shows during mulligan, hides during recruit/combat.

### 5. Caching: In-memory HashMap with 5-second TTL

**Choice:** Simple in-memory cache keyed by request parameters hash, 5-second TTL.

**Rationale:** Hero selection phase is brief (~30 seconds). Cache prevents duplicate API calls if user re-focuses window or events re-fire. TTL ensures fresh data for subsequent games. No persistence needed since stats are game-specific.

### 6. Available Races Workaround: Omit parameter initially

**Choice:** Make `battlegrounds_races` parameter optional. If not available, API returns stats averaged across all race combinations.

**Rationale:** Per open-issues.md, detecting available races requires memory reading (not portable). The API still returns useful stats without this parameter - just less filtered. Future enhancement could add manual race selection UI.

## Risks / Trade-offs

**[Risk] API Rate Limiting** → Mitigation: 5-second cache, request deduplication, error handling with exponential backoff

**[Risk] OAuth Token Expiry Mid-Game** → Mitigation: Check expiry before each request, refresh proactively if near expiry (5 minute buffer)

**[Risk] Trial Token Exhaustion** → Mitigation: Track remaining trials, show user-friendly message when exhausted, fall back to basic guides

**[Risk] Hero Detection False Positives** → Mitigation: Only trigger API call when exactly 2-4 hero entities detected in mulligan phase, validate CARDTYPE=HERO

**[Risk] Network Latency Blocking UI** → Mitigation: All API calls are async, spawned on tokio runtime, results sent via channel to GTK main loop

**[Trade-off] No MMR Filtering** → Accept reduced accuracy for simpler initial implementation. Stats still valuable without MMR filter.

**[Trade-off] No Anomaly Parameter** → Accept reduced accuracy. Anomalies affect hero performance but detection is complex. Future enhancement.

## Open Questions

1. **OAuth Setup UX**: How should users initially authenticate? Options:
   - Command-line `--login` flag that opens browser
   - Settings panel in overlay (requires visible, clickable UI)
   - Separate setup script
   
   **Proposed:** Start with `--login` CLI flag, add settings UI in Phase 7.

2. **Hero Card DBF ID Mapping**: Need card database to map detected CardIDs to DBF IDs for API calls. Options:
   - Embed static mapping in binary
   - Download cards.json from HearthstoneJSON project
   - Parse from game files
   
   **Proposed:** Download cards.json on first run, cache locally.

3. **Panel Positioning**: Where should hero panel appear relative to turn counter?
   - Same corner, stacked vertically
   - Different corner
   - User-configurable
   
   **Proposed:** Stack below turn counter initially, make configurable in Phase 7.
