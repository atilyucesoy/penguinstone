## 1. Dependencies and Project Setup

- [x] 1.1 Add reqwest dependency with rustls-tls and json features to Cargo.toml
- [x] 1.2 Add serde and serde_json dependencies (if not already present)
- [x] 1.3 Create `src/services/api/` module directory structure
- [x] 1.4 Export new api module in `src/services/mod.rs`

## 2. HTTP Client Infrastructure

- [x] 2.1 Create `src/services/api/client.rs` with base HTTP client wrapper
- [x] 2.2 Implement retry logic with exponential backoff (max 3 retries)
- [x] 2.3 Implement in-memory response cache with 5-second TTL
- [x] 2.4 Add request deduplication for concurrent identical requests
- [x] 2.5 Add unit tests for retry logic and caching

## 3. OAuth Token Management

- [x] 3.1 Create `src/services/api/auth.rs` for authentication handling
- [x] 3.2 Define OAuthData and TokenData structs matching HSReplay format
- [x] 3.3 Implement token loading from XDG data directory
- [x] 3.4 Implement token expiry checking and refresh logic
- [x] 3.5 Add unit tests for token management

## 4. Trial Token Support

- [x] 4.1 Define TrialData struct for trial token storage
- [x] 4.2 Implement trial token activation via API
- [x] 4.3 Implement trial token reuse within same game session
- [x] 4.4 Implement trial status checking (remaining trials)
- [x] 4.5 Add fallback behavior when trials exhausted

## 5. HSReplay/Tier7 API Client

- [x] 5.1 Create `src/services/api/hsreplay.rs` with HSReplayClient struct
- [x] 5.2 Implement get_hero_pick_stats() for Tier7 premium endpoint
- [x] 5.3 Implement get_hero_guides() for public fallback endpoint
- [x] 5.4 Define request/response data structures (HeroPickStatsParams, HeroStats, etc.)
- [x] 5.5 Add authentication header injection (Bearer token or X-Trial-Token)
- [x] 5.6 Add unit tests with mocked HTTP responses

## 6. Card Database Integration

- [x] 6.1 Create `src/data/cards.rs` for card database handling
- [x] 6.2 Implement CardID to DBF ID mapping
- [x] 6.3 Implement DBF ID to hero name mapping
- [x] 6.4 Add card database loading from bundled/downloaded JSON
- [x] 6.5 Add unit tests for card lookups

## 7. Hero Detection in Log Parser

- [x] 7.1 Add HeroSelectionStarted event to GameEvent enum
- [x] 7.2 Add HeroChoicesAvailable event with Vec<HeroChoice>
- [x] 7.3 Add HeroSelectionComplete event with chosen hero (HeroSelected)
- [x] 7.4 Implement hero entity detection during BEGIN_MULLIGAN phase
- [x] 7.5 Parse GameState.DebugPrintEntityChoices() for hero choices
- [x] 7.6 Parse GameState.SendChoices() for hero selection
- [x] 7.7 Add unit and integration tests for hero detection (9 unit + 3 integration)

## 8. HeroPickingViewModel

- [x] 8.1 Create `src/ui/hero_picking_viewmodel.rs` with HeroPickingViewModel struct
- [x] 8.2 Define HeroChoiceDisplay struct (entity_id, card_id, dbf_id, name)
- [x] 8.3 Define HeroStatsDisplay struct (tier, avg_placement, pick_rate, tier_letter, css_class)
- [x] 8.4 Implement state update methods (set_choices, set_stats, clear, resolve_dbf_ids)
- [x] 8.5 Implement sorting by average placement and tier
- [x] 8.6 Add unit tests for viewmodel state transitions (16 unit tests)

## 9. HeroPickingPanel UI

- [x] 9.1 Create `src/ui/panels/hero_picking.rs` implementing Panel trait
- [x] 9.2 Implement panel layout with GTK4 widgets (ListBox or Grid)
- [x] 9.3 Implement tier indicator with color coding (S=gold, A=green, B=blue, C=orange, D=red)
- [x] 9.4 Implement loading state display
- [x] 9.5 Implement error state display
- [x] 9.6 Add CSS styling for hero panel elements
- [x] 9.7 Export panel in `src/ui/panels/mod.rs`

## 10. Integration and Wiring

- [x] 10.1 Add UiMessage variants for hero picking events
- [x] 10.2 Wire hero detection events to UI channel in main.rs
- [x] 10.3 Wire API client initialization in main.rs
- [x] 10.4 Connect HeroPickingViewModel to HeroPickingPanel
- [x] 10.5 Add hero panel to overlay (shown/hidden based on phase)
- [x] 10.6 Trigger API call when HeroChoicesAvailable is received

## 11. Testing and Documentation

- [x] 11.1 Manual test: hero panel appears during hero selection (verified Feb 14 2026)
- [x] 11.2 Manual test: hero stats display correctly from API (verified Feb 14 2026)
- [x] 11.3 Manual test: panel hides after hero selection (verified Feb 14 2026)
- [x] 11.4 Manual test: fallback works without premium access (verified Feb 14 2026)
- [x] 11.5 Run rust-skills code review (Feb 11 2026)
- [x] 11.6 Update docs/implementation/ with Phase 3 progress
- [x] 11.7 Update tasks.md with completion status
