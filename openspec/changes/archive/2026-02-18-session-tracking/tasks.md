## 1. Dependencies and Module Setup

- [x] 1.1 Add `rusqlite` (with bundled feature) and `directories` crates to Cargo.toml
- [x] 1.2 Create `src/data/mod.rs` module with exports
- [x] 1.3 Create `src/data/database.rs` with Database struct stub
- [x] 1.4 Create `src/data/config.rs` with Config struct stub
- [x] 1.5 Update `src/lib.rs` to export the data module

## 2. Config Persistence

- [x] 2.1 Implement Config struct with `show_session_panel` and `auto_start_session` fields (serde derive)
- [x] 2.2 Implement `Config::config_path()` using directories crate for XDG_CONFIG_HOME
- [x] 2.3 Implement `Config::load()` to read JSON file with fallback to defaults
- [x] 2.4 Implement `Config::save()` to write pretty-printed JSON
- [x] 2.5 Add unit tests for config load/save/defaults

## 3. Database Schema and Initialization

- [x] 3.1 Implement `Database::new()` that creates/opens SQLite at XDG_DATA_HOME
- [x] 3.2 Add schema initialization (sessions and games tables) with migrations check
- [x] 3.3 Enable WAL mode for crash recovery
- [x] 3.4 Add unit tests for database initialization

## 4. Session Management

- [x] 4.1 Implement `Session` struct (id, started_at, ended_at, notes)
- [x] 4.2 Implement `Database::get_or_create_session()` - returns active session or creates new
- [x] 4.3 Implement `Database::end_session(id)` - sets ended_at timestamp
- [x] 4.4 Implement `Database::create_session()` - creates new session row
- [x] 4.5 Add unit tests for session CRUD operations

## 5. Game Recording

- [x] 5.1 Implement `GameRecord` struct (id, session_id, hero_card_id, placement, duration_secs, played_at)
- [x] 5.2 Implement `Database::record_game()` - inserts game record
- [x] 5.3 Implement `Database::get_games_for_session(session_id)` - returns games ordered by played_at desc
- [x] 5.4 Add unit tests for game recording and retrieval

## 6. Session Statistics

- [x] 6.1 Implement `SessionStats` struct (games_played, total_placement, top4_count, first_place_count)
- [x] 6.2 Implement `Database::get_session_stats(session_id)` - SQL aggregate query
- [x] 6.3 Add unit tests for statistics calculation

## 7. GameController Modifications

- [x] 7.1 Add `game_started_at: Option<Instant>` field to GameController
- [x] 7.2 Update StateChange::GameEnded to include `hero_card_id: Option<String>` and `duration_secs: Option<u64>`
- [x] 7.3 Set game_started_at when CreateGame event is processed
- [x] 7.4 Populate hero_card_id from local player's hero when emitting GameEnded
- [x] 7.5 Calculate duration_secs from game_started_at when emitting GameEnded
- [x] 7.6 Update existing tests for new GameEnded fields

## 8. SessionViewModel

- [x] 8.1 Create `src/ui/session_viewmodel.rs` with SessionViewModel struct
- [x] 8.2 Implement fields: games_played, total_placement, top4_count, first_place_count, current_session_id, is_visible
- [x] 8.3 Implement `add_game(placement: i32)` method
- [x] 8.4 Implement `avg_placement() -> Option<f32>` method
- [x] 8.5 Implement `top4_rate() -> Option<f32>` method
- [x] 8.6 Implement `reset_session(new_session_id: i64)` method
- [x] 8.7 Implement `set_visible(bool)` and `is_visible() -> bool` methods
- [x] 8.8 Add unit tests for all viewmodel methods
- [x] 8.9 Update `src/ui/mod.rs` to export SessionViewModel

## 9. SessionPanel UI

- [x] 9.1 Create `src/ui/panels/session.rs` with SessionPanel struct
- [x] 9.2 Implement Panel trait (widget, set_visible, update)
- [x] 9.3 Create GTK4 layout: vertical box with labels for Games, Avg, Top4%, 1st
- [x] 9.4 Implement update logic with 250ms polling from viewmodel
- [x] 9.5 Add CSS styling matching other panels
- [x] 9.6 Update `src/ui/panels/mod.rs` to export SessionPanel

## 10. Integration and Wiring

- [x] 10.1 Initialize Database in main.rs on startup
- [x] 10.2 Load or create session on startup
- [x] 10.3 Initialize SessionViewModel with stats from database
- [x] 10.4 Add SessionPanel to PanelContainer at BottomLeft position
- [x] 10.5 Add UiMessage::GameRecorded variant
- [x] 10.6 Handle UiMessage::GameRecorded in message loop to update SessionViewModel
- [x] 10.7 Update StateChange::GameEnded handler to record game and send GameRecorded message

## 11. Testing and Documentation

- [x] 11.1 Run all tests: `cargo test`
- [x] 11.2 Run clippy: `cargo clippy`
- [ ] 11.3 Manual test: start tracker, play game, verify session stats update
- [ ] 11.4 Manual test: restart tracker, verify session persists
- [x] 11.5 Run rust-skills code review
- [ ] 11.6 Update documentation
