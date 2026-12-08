# Tasks - Battlegrounds Tracker Linux

## Current Phase: Phase 4 - Session Tracking (COMPLETE)

### Current Task: Support Steam Battle.net Hearthstone installation

- [x] Locate the active Steam Proton prefix and Hearthstone log layout.
- [x] Update auto-discovery for Battle.net/Steam layouts.
- [x] Add regression tests and documentation.
- [x] Run verification, rust-skills review, and commit/push.

### Follow-up: UI startup debugging

- [x] Reproduce startup with the packaged AppImage.
- [x] Confirm the stale AppImage still searched the old Bottles log path.
- [x] Rebuild the AppImage with Steam Battle.net discovery and verify it selects
      the active Proton prefix.
- [ ] User verification while entering a Battlegrounds match.

### Previous Task: Phase 5 Planning - In-Game Win Chances (wayfinder)

Planning for Phase 5's win-odds feature is tracked in a wayfinder map:
`.scratch/win-chances/map.md` (local markdown tracker, outside the tracker repo).
Openspec is waived for this effort by user decision. Research baseline:
docs/analysis/memory-reading-linux.md (Sep 2026) — win chances are feasible log-only via
Firestone's open simulator (`@firestone-hs/simulate-bgs-battle`) as a Node sidecar.
Tickets: 01/02/04 RESOLVED (research ×2 + sidecar spike: 8000 sims ≈0.75s incl. cold start,
2 workers; unknown cardId returns silent garbage — mapper must validate cardIds).
03 RESOLVED (odds UI spec: dedicated panel, W/T/L % + color bar, dimmed during shop,
composition-guides minimize pattern).
05 RESOLVED (architecture: snapshot in main.rs CombatStarted arm, persistent lazy sidecar
owned by simulator.rs service, own JSON-lines sidecar, UiMessage→OddsViewModel,
once-per-combat, 80% timeout budget).
06 RESOLVED (packaging: system nodejs required, npm packages vendored into AppImage,
sim version pinned per release, offline sim path; AppImage 18→~45 MB).
08 RESOLVED (perf: 8000 sims, 2 workers default + config knob, 4s maxAcceptableDuration,
no throttling).

### MAP COMPLETE — all 7 tickets resolved (01-08), route to shipped feature is clear.
Next: implementation sessions (per AGENTS.md rules: rust-skills review, tests, docs,
commit & push). Reference build order: cardId/tag fixes (ticket 02) → sidecar/ +
simulator.rs service (05) → mapper + validation → OddsPanel (03) → Containerfile (06).

### Recent Changes (Documentation reconciliation, Sep 2026)

Docs-only pass (no code changes) bringing standing documentation in line with
the shipped win-chances + log-based opponent board features:

- `docs/appimage.md`: system Node.js ≥ 18 prerequisite (`BG_SIM_NODE_PATH`
  override), bundled sidecar + node_modules + card DB (AppImage ~25MB,
  offline odds), `BG_SIM_*` env vars, sidecar readiness logging.
- `docs/features.md` + `docs/analysis/battlegrounds-features.md`: items 4
  (Bob's Buddy sim → IMPLEMENTED as Firestone simulator sidecar; deliberate
  exclusions: hero powers, quests/anomalies, validTribes) and 7
  (Opponent Board History → IMPLEMENTED log-based, no memory reading) now
  describe the shipped implementations; portability summary updated.
- `docs/README.md`: added `memory-reading-linux.md` and root tracking docs to
  the tree; "Win chances & opponent board" quick links.
- `docs/architecture/components.md`: shipped sections for
  `SimulatorService` + sidecar protocol, `sim_mapper`, `OpponentBoards`
  (+SQLite), `CardArtService`, `OddsViewModel`, opponent-board popup.
- `docs/architecture/data-flow.md`: shipped win-chances flow (incl.
  mid-combat rerun scheduling) + opponent-board capture/popup flow;
  simulation-error behavior corrected (cardId rejection, not vanilla-fallback).
- New `docs/configuration.md`: user-facing config + env reference
  (`mid_combat_reruns`, `BG_SIM_NODE_PATH`, `BG_SIM_SIDECAR_DIR`,
  `BG_SIM_WORKERS`; defaults verified against `src/data/config.rs` and
  `src/services/simulator.rs`).
- Cross-checked `improvements.md` / `open-issues.md`: screenshot-pipeline
  entries already marked OBSOLETE/REPLACED by Session C; no stragglers found.

### Recent Changes (ACC2 — mid-combat odds re-simulation, Sep 22 2026)

Goal: close the last structural accuracy gap — odds were a static pre-combat
snapshot while the watched fight's in-combat scaling (deaths, token ticks,
trinket effects) changed the actual outcome odds.

Changes:
- `src/controller.rs`: debounced rerun scheduler inside the watched-combat
  window (CombatStarted → WatchedCombatEnded): `Damage`/`Atk`/`Health`/`Zone`
  tag changes on a combat participant's board minions/attached enchantments
  (never hero/player entities) pass a 2 s debounce (clock starts at combat
  start so the opening flood can't fire instantly) + 4-per-combat cap +
  mid_combat_reruns feature switch, → new `StateChange::OddsRerun`.
- `src/main.rs`: `OddsRerun` arm rebuilds `build_battle_input` from the
  CURRENT state (same dispatch gates), dispatches with a NEW generation and
  a stale-guard (only the newest odds dispatch may deliver `Computed`, so
  overlapping ids can't mix in the panel); results update the numbers in
  place; rerun inputs are deliberately NOT recorded into `OpponentBoards`
  (combat-start "last seen board" semantics preserved); app config switch
  `mid_combat_reruns` (default ON) gates both controller+dispatcher.
- `src/services/sim_mapper.rs`: dead minions (mapped health ≤ 0 incl.
  enchant merge) are excluded from boards generally — no-op at combat start,
  required for every mid-combat rebuild where dead minions linger in
  ZONE_PLAY.
- `src/services/simulator.rs`: test for stale-id result ignoring.
- `src/data/config.rs`: `mid_combat_reruns` (default ON, forward-compatible).
- `examples/diag_acc2.rs`: replay harness emulating the rerun cadence and
  comparing baseline vs final-rerun predictions against actual outcomes.

**Measured (real session logs):** baseline 1/16 → 14/16 predicted-vs-actual;
the W≈100%-but-lost class: 8 misses closed by reruns in one session alone.
Details in docs/tech-debt.md ACC2 section.

Tests: 14 new (controller scheduler: debounce/cap/window/switch/scope;
simulator stale-id; mapper dead-minion; config switch; main.rs generation
stale-guard + in-place viewmodel updates). `cargo test --all-targets` green
(24 test crates, 0 failed), clippy clean.

### Recent Changes (ACC1 — trinkets + globalInfo mapped into sim inputs, Sep 22 2026)

Goal: close the dominant sim-input gap — start-of-combat trinket effects
(e.g. "All Will Burn!" +2 ATK to all minions) and per-player lobby counters
were never shipped to the simulator.

Changes:
- `src/services/log_parser.rs`:
  - `CHANGE_ENTITY` support (in-place card-id transformation with tag block,
    handled like SHOW_ENTITY). Trinket pickup renames the
    `BG30_Trinket_1st/2nd` placeholder in place, so trinket entities kept
    their placeholder card id forever; also fixes golden minion upgrades.
  - `BATTLEGROUND_TRINKET` (= 44) added to the CARDTYPE value map.
  - New `TAG_CHANGE Entity=<battleTag> tag=… value=…` form parsed as
    `EntityEvent::TagChangeNamed` — previously dropped entirely; this is the
    ONLY carrier of player-entity counter updates (gold spent, pirates
    summoned, spells cast, tavern spell buffs, ...).
  - New `GameState.DebugPrintGame() - PlayerID=N, PlayerName=<battleTag>`
    parse → `PlayerEvent::BattleTag` registry entries.
- `src/controller.rs`: battle-tag registry (name → player id);
  `TagChangeNamed` resolved to the player entity and applied as a normal tag
  change; unresolved names dropped with a debug log (never guessed).
- `src/services/sim_mapper.rs`: `board_info` now emits, per side:
  - `player.trinkets`: `{cardId, entityId, scriptDataNum1/2/6}` for equipped
    trinkets (CARDTYPE 44, zone PLAY); placeholders excluded (no sim
    semantics); omitted entirely when none equipped.
  - `player.globalInfo`: verified counter table (numeric tag id + log tag
    name → sim field, both forms stored as distinct Unknown keys); only
    counters the log demonstrably carries are emitted; key omitted when none.
  - `sim_input_summary` now reports trinket ids and globalInfo keys so live
    dispatch debug lines show the new data.
- `examples/diag_replay.rs`: dumps trinkets/globalInfo for diagnosis.
- FIX10 enchantment pass-through unchanged; hero powers / quests / anomalies /
  validTribes remain deliberately unmapped (standing policy).

Tests: 343 lib + 46 integration (5 new: CHANGE_ENTITY, battle-tag parse,
named TAG_CHANGE parse, TAG_CHANGE regression, named-change controller
resolution; plus mapper trinket/globalInfo tests). fmt clean, clippy 0
warnings.

Replay verification (diag_fix4, Sep 20–22 logs): sidecar accepts every
payload (0 sim failures → all trinket ids pass card-DB validation);
scorable-combat hit rate unchanged (1/6, 0/2, 0/11 before = after) — the
dominant remaining miss (W≈100% predicted but LOST) predates this change and
stems from in-combat scaling, not missing input data. Details in
docs/tech-debt.md "ACC1".

### Recent Changes (FIX10 — attached-enchantment stat merge into sim inputs, Sep 21 2026)

**User session (18:41:20Z, Power.log Hearthstone_2026_09_21_20_08_53): odds
systematically pessimistic ("I'm always losing, but I'm not really losing
all the time"). Session log saturated with Persistent Poet Player Enchant
[DNT] and Wax Warband stat-carrying enchantment entities that the mapper
ignored (mapped from minion tags only).**

Fix:
- `src/core/game_tag.rs`: added named tags `ATTACHED` (id 1256) and
  `TAG_SCRIPT_DATA_NUM_1/2` (previously silently stored as opaque
  Unknown(...) names, invisible to consumers).
- `src/services/sim_mapper.rs`: for each board minion (and each side's
  `board_info`), all attached enchantment entities (CARDTYPE ENCHANTMENT,
  ATTACHED = host entity id) are now:
  1. **stat-merged**: their ATK/HEALTH tags are added to the minion's mapped
     attack/health (covers persistent-token/player-enchant buffs that live
     only on the enchantment at dispatch time), and
  2. **pass-through**: shipped as a sidecar `enchantments` array
     (`{cardId, tagScriptDataNum1/2, timing}` — script data with ATK/HEALTH
     fallback like the reference tracker's `SetBloodGemStats`) so the
     simulator's per-card enchantment semantics apply combat behaviors.
  `record_opponent_board` reuses the same `battle_input`, so popup tiles get
  the merged stats automatically.
- New diag `examples/diag_fix10.rs` (replay + ATTACHED audit).

Verification: `cargo test --all-targets` green (new merge unit tests with
synthetic log-shaped enchant entities; 379 total), clippy 0 warnings, fmt.
Replay harness (`diag_fix4`, 10 dispatched combats incl. this session):
identical predictions/hit-rate before/after — the honest finding, via
`diag_fix10`, is that at dispatch time of this session's dispatchable
combats all 87 attached enchantments carried 0 ATK/HEALTH (growth was
already tagged on the minions themselves), so the pessimism from the user
dispatch summaries traces largely to combat-time scaling gaps (dispatch at
combat start vs. effects applied during the fight) and remaining
trinkets/hero-power/globalInfo gaps, not to this dispatch-time merge. The
merge still fixes the general dispatch-time-lag class and popup tiles.
Remaining gaps documented in docs/tech-debt.md (Fix 10 section).

### Recent Changes (FIX9 batch — mid-game restart: game_id wiring, catchup snapshot deferrals, odds panel gate)

**User session log (18:21:13Z, post-fix-8 build): catchup combat snapshots
deferred ×7 and never fulfilled (popup "No board seen yet" everywhere);
live combats warned "No game_id at combat start — opponent board not
recorded"; odds were computed and delivered (Odds Computed in the log) but
the odds panel never appeared.**

**Fix 9.1 — sim wiring never got the game_id on a mid-game restart.** The
game_id parsed from `CREATE_GAME` was only attached to `sim_wiring.game_id`
on the real-time `StateChange::GameStarted` path, which catch-up replay
skips (`controller.rs` suppresses GameStarted in catch-up mode). At the
catchup-complete marker the parsed id was consumed via
`pending_game_id.take()` and discarded — so every live combat after a
mid-game restart dispatched sims but silently skipped the opponent-board
recording. Meanwhile `try_catchup_snapshot` treats a missing game_id as
`Captured` (without recording), which silently dropped the catchup
snapshots too. Root cause spans two code paths:
- `src/main.rs` (log loop): the parsed game_id is now attached to the sim
  wiring as soon as `CREATE_GAME` is parsed (with `boards.new_game()` like
  `GameStarted` does); the marker handler is now idempotent (attaches only
  when it actually changed). The real-time `GameStarted` handler no longer
  clobbers a catch-up-attached game_id with a fallback id.
- `try_catchup_snapshot` no longer lies: no game_id ⇒ `Incomplete`, so the
  capture stays pending and is fulfilable once the id exists.

**Fix 9.2 — catchup deferred captures were dropped, never fulfilled.**
`deferred_catchup_captures` was declared as a LOCAL `Vec` inside
`process_and_dispatch`, so every pending capture evaporated after each
log event — the "retry on every subsequent catch-up event" promised by the
doc comment never happened, and any leftovers were dropped at catchup end.
Fix:
- The pending list now lives in `run_log_watcher`'s loop scope (survives
  across events) and is threaded through `process_and_dispatch`.
- New `retry_deferred_catchup_captures()` (per-event retry, catch-up only)
  and `fulfill_pending_catchup_captures()`:
- At the catchup-complete marker, before the list is cleared, a **final
  capture pass** attempts every still-pending snapshot against the
  post-catchup state — by then every opponent's player number/hero is
  resolved, so each pending capture becomes the "last seen" board the popup
  needs. One info line per fulfilled snapshot, warn for stragglers.

**Fix 9.3 (odds panel never showed despite Computed being delivered).**
`OddsPanelWindow`'s poll timer renders/hides exclusively via the
viewmodel's `should_show_panel()`, which requires the overlay gate
(`set_overlay_visible`). `update_odds_gate()` was only ever called in
`WindowCommand::HearthstoneStopped` — never where `hs_running` or
`bg_active` are SET (HearthstoneRunning, `GameCommand::Started`,
`GameCommand::Ended`, `GameCommand::CatchupComplete`). On a mid-game
restart, `CatchupComplete` set `bg_active=true`, but the viewmodel gate
stayed `false` forever; the panel's own `show()` was immediately reversed
by the poll timer's `sync_visibility()` (target = Hidden), and the panel
never appeared even with a fresh result. Fix: `update_odds_gate()` is now
called at all four gate-input mutation sites.

- Tests (all in `src/main.rs`):
  - `catchup_deferred_capture_survives_and_fulfills_when_player_id_arrives`
    — deferred capture survives across events and fulfils once PLAYER_ID
    resolves.
  - `catchup_complete_final_pass_fulfills_every_pending_snapshot` — the
    final pass captures every pending snapshot at catchup completion.
  - `replay_mid_game_fixture_every_opponent_has_snapshot_after_catchup`
    replays `tests/fixtures/mid_game_catchup_turn7.log` through
    `process_and_dispatch` (CREATE_GAME game_id attach + final capture
    pass mirroring the log loop) and asserts `current_snapshot(n)` is
    `Some` for every opponent.
  - `odds_panel_visible_throughout_mid_game_catchup_combat_sequence` —
    regression for the exact UI sequence: CatchupComplete (gate opens) →
    CombatStarted → Computed → WatchedCombatEnded (stale-dim, still
    visible) → CombatStarted (panel never hidden).
- Verification: `cargo test --all-targets` green (373+ tests incl. these
  4), `cargo fmt` clean, `cargo clippy --all-targets` 0 warnings.

### Recent Changes (FIX batch — odds panel vanishes during watched combat + no snapshots after mid-game restart)

**Fix 8 (user report): the odds panel "vanished in each combat phase" — the odds
panel flipped to its stale/shop styling ~1.3 s after combat start, while the fight
was still on screen. Root cause: the panel followed GameState's
`BOARD_VISUAL_STATE = 1` flip, which lands as soon as the server resolves the
fight — not when the player stops watching it (session `tracker.log`, turn 12:
combat start 20:55:10.99Z, GameState flip back at 20:55:12.33Z, while the
PowerTaskList client-side flip only landed at 20:55:53.38Z, ~41 s later).**
- `src/services/log_parser.rs`:
  - `BOARD_VISUAL_STATE` TAG_CHANGE lines are now emitted as a dedicated
    `EntityEvent::BoardVisualStateTag { value, power_task_list }`, tagged by
    which debug stream (`GameState` vs `PowerTaskList.DebugPrintPower`) the
    line came from. The stream source is threaded through `parse_content`
    (and the `pending_lines` queue now carries `(content, stream)` tuples).
- `src/controller.rs`:
  - GameState stays the phase authority (snapshots, sim dispatch, turn
    machine — unchanged).
  - New odds-panel-only UI combat window: opens at live `CombatStarted`,
    closes at the **PowerTaskList** stream's `BOARD_VISUAL_STATE 2→1` flip,
    emitting a new `StateChange::WatchedCombatEnded`. The GameState flip no
    longer closes the window. Catch-up replay neither opens nor closes the
    window.
- `src/ui/`: `GameCommand::WatchedCombatEnded` routes to
  `OddsViewModel::on_watched_combat_ended()` — stale-dim now starts when the
  player stops watching (the panel keeps live styling, opacity 0.75, for the
  whole watched combat). `GameCommand::RecruitStarted` no longer flips the
  odds panel.

**Fix 9 (user report, confirmed from the same session log): after a mid-game
restart the catch-up replay skipped all 12 `CombatStarted` events
(`Skipping CombatStarted during catchup`), leaving `OpponentBoards` empty;
the board popup showed "No board seen yet" for every opponent until a live
combat happened.**
- `src/controller.rs`: catch-up `CombatStarted` events are no longer
  suppressed — they are emitted as
  `StateChange::CombatStarted { next_opponent_id, is_catchup: true }`.
- `src/main.rs`: catch-up `CombatStarted` routes ONLY to the opponent-board
  capture (data layer from e10a773): `try_catchup_snapshot()` records the
  snapshot into `OpponentBoards` with the historical combat turn — the
  simulator is never dispatched and no UI combat flip is sent during catch-up.
  Because opponent-side tags (PLAYER_ID, minions) arrive a few log lines after
  the replayed phase flip, failed attempts are deferred and retried on each
  subsequent catch-up event (no timers — a timer would snapshot the WRONG,
  current board); leftovers are dropped when catch-up mode ends.
- Result: immediately after a mid-game restart, hovering an opponent shows
  their board from their last replayed combat, with the "Turn N (last seen)"
  staleness label. Post-elimination ghosts get displayed via the existing
  ghost resolution (0128a9e).
- Tests: `test_watched_combat_window_outlasts_state_phase_flip` (controller),
  `test_catchup_combat_started_is_tagged` (controller),
  `test_parse_board_visual_state` (parser stream tagging),
  `test_catchup_captures_opponent_board_snapshots` (end-to-end from the real
  mid-game replay fixture: one snapshot per replayed combat, none run sims).
  `cargo test --all-targets` green (371 tests), clippy clean.

### Recent Changes (UI fix — ghost hero resolution for dead opponents in board popup)

**Fix 7 (user report): hovering a DEAD opponent showed “Kel'Thuzad” in the board popup
hero header/art — technically correct (the game stages a Kel'Thuzad ghost on the dead
player's board) but useless, since every dead opponent looks identical. The user should
see the dead player's original hero identity plus an explicit eliminated marker.**
- `src/core/game_state.rs`:
  - New `GHOST_HERO_CARD_ID` constant (`"TB_BaconShop_HERO_KelThuzad"`) + case-insensitive
    `is_ghost_hero` check. Card id confirmed from the HearthDb entity cache (Hearthstone
    Deck Tracker's bundled database): `TB_BaconShop_HERO_KelThuzad`, card db id 59194 —
    the only BaconShop (Battlegrounds) Kel'Thuzad hero variant.
  - `opponent_names()` now prefers a non-ghost hero row over the post-elimination ghost
    row when two rows share a player_number (ghost = new hero entity linked to the dead
    player's number via its PLAYER_ID tag) — the opponent list keeps showing the real
    hero name after elimination.
  - New `display_name_for(player_number)`: ghost-aware single-opponent display name
    (prefers the dead player's original row) — used by the combat-odds name source.
- `src/services/opponent_board/`:
  - New `HeroDisplay { hero_card_id, is_ghost }` + `resolve_hero_display(current, history)`:
    when a snapshot's hero is the ghost, the last non-ghost hero from the player's
    snapshot history (last board seen while alive) is the display hero; falls back to
    the ghost card id when no pre-elimination snapshot exists.
  - Re-exports `GHOST_HERO_CARD_ID` / `is_ghost_hero` alongside the snapshot API.
- `src/ui/panels/opponent_board_popup.rs`:
  - `BoardSpec` gained `is_ghost`; `build_board_spec(snapshot, hero)` takes the ghost
    resolution.
  - Header: resolved ORIGINAL hero name (via the shared card-name DB) + hero orb art
    from the original hero card; explicit `"Ghost (eliminated)"` badge (`.ghost-badge`,
    muted violet italic). Staleness label (`Turn N (last seen)`) unchanged and still
    refers to the snapshot turn.
- `src/main.rs`: popup hover callback resolves the hero from snapshot history before
  showing; both combat-simulation name sites (`attempt_pending_combat_sim` and the
  dispatch path) now use `display_name_for` so “Combat odds vs <name>” reads the real
  player name instead of Kel'Thuzad.
- Tests: ghost-hero detection, history resolution (pass-through / step-past-ghost /
  no-history fallback), opponent-names ghost preference, `display_name_for`, BoardSpec
  ghost mapping + badge text/CSS. `cargo test --all-targets` green (330+ passing),
  `cargo fmt` applied, `cargo clippy --all-targets` 0 warnings.
- Grid, gems, pips, art caching and history capture unchanged.

### Recent Changes (UI fix — opponent board popup background + width)

**Visual bug fix: popup rendered its tiles/text over the game frame with no panel
background, and stretched much wider than its content (hp/turn label pushed far right).**
- `src/ui/panels/opponent_board_popup.rs` (container/background fix only — grid, gems,
  pips, staleness label, async art loading and fallback tiles untouched):
  - Themed background moved off the layer-shell window onto the content container,
    mirroring the opponents-list pattern: window gets `opponent-board-popup-window`
    (transparent), the content `GtkBox` gets `opponent-board-popup` — dark rounded
    background `rgba(20, 20, 30, 0.95)` + `BORDER_PANEL`-style border + 10/12px padding,
    same values as the shared theme / opponents list panel.
  - Width now driven by the tile grid (new `GRID_MIN_WIDTH` width request = 7 tiles),
    `default_width(640)` removed from the window, hero-name label no longer expands
    (max 14 chars, ellipsized) — hp / "Turn N (last seen)" labels sit adjacent to the name.
  - Top-center positioning estimate updated to match the grid-driven width.
- Tests: popup CSS test extended (window transparent class + container bg).
  `cargo test --all-targets` green (364 tests incl. the flaky-waived count),
  `cargo clippy --all-targets` 0 warnings, `cargo fmt` clean.

### Recent Changes (STEP-BOARD3, Session C — popup UI rebuild + screenshot removal)

**Feature: log-based opponent board — final step.**
- Popup rebuilt (`src/ui/panels/opponent_board_popup.rs`): card-tile grid of the hovered
  opponent's last-seen board snapshot (from `OpponentBoards`). Circular art crops via cairo
  circular clip (`DrawingArea` draw-func + `set_source_pixbuf`), attack/health gems overlaid
  at bottom corners, keyword letter pips (T/D/P/V/W/R/C/S), golden tint ring.
  Header: hero orb + name + hpLeft + **"Turn N (last seen)" staleness label**.
  Stale-fallback: while the current combat's snapshot isn't captured yet the popup shows the
  previous board with its staleness label (feature's core promise).
  Text-stat fallback when art is unavailable (offline/CDN miss/negative cache): dark disc with
  cardId text + caption from the shared cards.json cache (lazily loaded in a background
  thread); art loads async via glib spawn + shared tokio runtime in `CardArtService` (new
  `shared_runtime`), never blocking popup open on network.
- Hover wiring (`opponent_list.rs`, `main.rs`): hover passes player number; the popup resolves
  `board.current_snapshot(player_number)`. `OpponentInfo` lost screenshot fields, gained
  `has_snapshot` (🪶 indicator). `HoverCallback` simplified to `Option<OpponentInfo>`.
- **Screenshot pipeline removed:** `src/services/screen_capture.rs` deleted; `xcap` +
  `image` crate dependencies removed; `OpponentCommand::CaptureBoard` variant removed; the
  CombatStarted screenshot hook and the 4 s timed-capture path (`message_handler.rs`) removed;
  stale screenshot-folder cleanup removed from startup. Nothing else used the screenshot
  infra (grep-verified before deletion), so it was deleted whole. Game-id helpers
  (`generate_game_id`, `parse_game_id_from_log_timestamp`, `get_current_date`) were extracted
  into a new `src/services/game_id.rs` (parsing rules + tests unchanged) — they now serve the
  SQLite opponent-board history keying, not screenshots.
- Docs: improvements #12/#14/#18/#19 marked OBSOLETE/REPLACED (status lines updated, entries
  kept per instruction); feature #17 marked OBSOLETE; open-issue #11 annotated. Session-window
  screenshots: none exist anywhere else — nothing else depended on the screenshot infra.
- Tests: game-id unit tests ported into `services/game_id.rs`; popup model tests
  (staleness label, board spec order/keywords, CSS). `cargo test --all-targets` green
  (363 tests; pre-existing parallel env-var flake in `log_watcher::test_env_override_with_file_path`
  — passes with `--test-threads=1`, fails identically on HEAD before this change).
  Clippy --all-targets 0 warnings; `cargo fmt` clean.

### Recent Changes (STEP-BOARD2, Session B — card art fetch/cache service)

**Card-art service for the upcoming opponent-board popup (no UI changes yet) — COMPLETE**

- New `src/services/card_art.rs`: async `CardArtService` (Arc-exposed) that
  resolves HearthstoneJSON art crops to cached files:
  `https://art.hearthstonejson.com/v1/256x/{cardId}.jpg`. URL verified live
  (HTTP 200, `image/jpeg` for CS2_041; the `crop/256x` path returns 404 — the
  `/v1/256x/{id}.jpg` artcrop pattern is what the CDN serves and matches
  hearthlinux's `bgtracker/data/art.py::ARTCROP_URL`). Same crop style serves
  hero portraits for the header.
- Disk cache at `$XDG_CACHE_HOME/battlegrounds-tracker/art/<cardId>.jpg`
  (atomic write: temp file + rename; path-unsafe id chars stripped).
- In-flight dedupe via `tokio::sync::watch` fan-out (N concurrent hover
  lookups of one card = one download), envelope-mirroring the in-flight
  dedupe pattern in `api/client.rs`; downloads capped by a 4-permit
  semaphore, 15s HTTP timeout, reuses the repo's reqwest stack.
- Offline-first: fetch failures negative-cache for 10 min (10-min TTL, retry
  after); 404 and transport errors both surface as `ArtError::NotFound`, so
  the UI can render a text-stat tile (later step). Golden ids (`..._G`)
  fall back to the base card's art (hearthlinux behavior).
- 8 unit tests (cache path resolution, negative cache, URL construction,
  dedupe, golden fallback) — all network-dependent fetches run against an
  unreachable localhost endpoint (no real HTTP in tests).
- Wired as `Arc<CardArtService>` in `CombatSimWiring` (main.rs) for the popup
  step; no UI hooked up yet.

**Log-derived opponent board, step 1: data layer only (no UI changes) — COMPLETE**

Implements the user-approved pure-log board design (see `.scratch/win-chances/`
in the repo root parent): the opponent board is captured from the SAME
`battle_input` value the combat-odds simulator consumes, stored in an
in-memory `OpponentMemory` keyed by player number, and persisted to SQLite
for post-game review.

- **New module `src/services/opponent_board/`** (3 files):
  - `snapshot.rs` — typed `BoardSnapshot` + `MinionSnapshot` (serde,
    camelCase JSON) extracted from the mapper's `battle_input`
    (`BoardSnapshot::from_battle_input`, opponent side only). Per minion:
    cardId, attack/health, golden, taunt, divine shield, poisonous,
    venomous, windfury, reborn, cleave, stealth, board position. Hero card
    id + hpLeft, tracker turn, game id, capture timestamp.
  - `store.rs` — SQLite store (`rusqlite`, bundled): `opponent_boards`
    table (game_id, player_number, hero_card_id, hp_left, turn,
    minions_json, captured_at) + index. APIs: insert, latest-per-player,
    full history per game+player.
  - `mod.rs` — `OpponentBoards` service (Arc-shareable): `record()`
    (always to memory; SQLite write failure logs a warning and degrades to
    in-memory only), `new_game()` reset, `current_snapshot(player)` and
    `history(game, player)` for the popup in a later step.
- **Capture points in `main.rs`**: both sim dispatch success points now also
  record the snapshot — the `CombatStarted` immediate-dispatch path and the
  `PendingCombatSim` retry-dispatch path (`service_pending_combat_sim`),
  both gated the same as the sim (never during catchup). `CombatSimWiring`
  gained `game_id` (set on `GameStarted`, cleared on `GameEnded`) and the
  `boards` Arc; memory resets on each new game.
- **Persistence recreated**: SQLite had been removed entirely (Feb 21);
  reintroduced here scoped to board data (`tracker.db` under the XDG data
  dir). Strongly typed errors, no guessed values, DB-independent runtime.
- **Tests added (5)**: snapshot capture from a synthetic mapper input,
  in-memory overwrite/new-game reset, serde JSON round-trip + missing-field
  handling, SQLite persistence round-trip incl. latest-per-player + history
  queries. `cargo test --all-targets` green (363 tests), clippy 0 warnings.
- **Not touched (later steps)**: `screen_capture.rs`, popup UI, art, odds panel.

### Recent Changes (Sep 20 2026, bug fix — Fix 5: odds panel gated by global overlay visibility)

**Win-Chances Fix 5: odds panel/restore button never shows when Hearthstone is
not running (single source of truth) — COMPLETE**

- **Bug:** the odds panel's 250 ms polling timer decided visibility purely
  from the viewmodel (`should_show_panel()` / `should_show_restore_button()`),
  with no knowledge of `hs_running`/`bg_active`, so a stale Power.log catch-up
  result or a startup-time simulator setup error (Node.js missing) could pop
  the panel up without any game running.
- **OddsViewModel gate.** Added `overlay_visible` state with
  `set_overlay_visible(bool)` / `is_overlay_visible()` (HS running AND BG
  active). `should_show_panel()`, `should_show_restore_button()`,
  `should_show()` now all require the gate; the gate is folded into
  `state_hash()` so the poller re-syncs on gate flips. Content state
  (including a pending setup error) is kept while the gate is closed — only
  rendering is suppressed — and minimize state is preserved across gate
  toggles so the restore button reappears correctly.
- **UiMessageHandler mirror.** New `update_odds_gate()` sets
  `vm.set_overlay_visible(hs_running && bg_active)` from the same places the
  handler tracks those flags: `WindowCommand::HearthstoneRunning/Stopped`,
  `GameCommand::Started`, `GameCommand::Ended`,
  `GameCommand::CatchupComplete` (mid-game detection). Duplicate
  `odds_window.hide()` call in HearthstoneStopped cleaned up.
- **Sim dispatch gated (audit result).** The catch-up skip in the controller
  (`is_catchup`) and the `!controller.is_catchup()` check around the
  CombatStarted snapshot dispatch are both correct — but the pending-retry
  loop (`service_pending_combat_sim` retries at 300/900/2000 ms) could still
  fire without Hearthstone running (game closed mid-retry). Added a shared
  `Arc<AtomicBool>` hs-running flag set by the window-detector forwarder
  (`HearthstoneRunning/Stopped`); `run_log_watcher` drops any pending combat
  simulation as soon as a retry deadline fires while HS is not running.
- **Tests.** 7 new OddsViewModel gate tests (gate off hides with result,
  setup error kept pending but hidden, gate reopen shows again, minimize
  preserved across toggles, gate flip detected by `state_hash`, default
  closed); existing content tests updated for the gate. No message-handler
  test module exists for the odds pattern; HearthstoneStopped clearing is
  unchanged.
- cargo test --all-targets 358 green; clippy --all-targets 0 warnings; rust-skills review applied.

### Recent Changes (Sep 20 2026, bug fix — Fix 4: panel opacity/bar polish + odds honesty + accuracy diagnosis)

**Win-Chances Fix 4: steady-dim panel opacity, deterministic proportional color
bar, honest extreme-odds display + replay verification of predicted vs actual
outcomes — COMPLETE**

- **Opacity (user report: panel brightens at combat start, too bright overall).**
  `ui/panels/odds_panel.rs`: the panel is now styled at a steady, dim opacity in
  BOTH phases (`PANEL_OPACITY = 0.75`), combat start produces no flash/full-opacity
  jump; the stale (Recruit) state is only slightly dimmer (`0.6`, was `0.45`) so
  the combat-vs-recruit distinction is subtle. No hard bright state exists anymore.
- **Color bar (user report: fills inconsistently).** Root cause confirmed: the six
  box segments relied on GTK box space-distribution (not proportional to their
  minimum widths → fills sometimes fell short). Replaced the three sized GtkBoxes
  with ONE full-width `DrawingArea` whose `draw_func` maps each segment from the
  percentages onto the REAL allocation in pixels; the last segment clips to the
  right edge so the bar always spans the full inner width — identical for the
  same numbers at any panel width. The per-segment CSS classes/colors are now
  drawn via cairo (theme colors converted at draw time).
- **Accuracy (user report: predicted W 100% but lost clearly).** Diagnosed with
  the replay tooling on the session's Power.log (turn 4 vs Master Nguyen): at the
  dispatch point the opp board (Forest Rover 1/1, Intrepid Botanist 3/4,
  2× Prodigious Tusker 2/5) exactly matches the log's SHOW_ENTITY/combat-copy
  values, and the local board matched too — no mapper/parser staleness. The miss
  is the documented v1 sim-input gap: start-of-combat effects (trinket "ALL Will
  Burn!" gives ALL minions +2 ATK right after our snapshot — confirmed on every
  minion in the log), per-player "this game" buffs (beetles), in-combat blood-gem
  scaling (Rally/Prodigious Tusker), and unmerged enchantment entities. Per
  instructions no numbers were hacked: the panel now shows extreme predictions
  honestly as `>99%` / `<1%` (new `format_pct`), and the full gap analysis is
  documented in `docs/tech-debt.md` (Win-Chances Accuracy Gaps).
- **Replay verification extended:** new `examples/diag_fix4.rs` replays a real
  Power.log through the production parser → controller pipeline, at every combat
  runs the real sidecar for the predicted W/T/L, reads the actual result from
  hero effective-health deltas (CombatStarted → next RecruitStarted), prints one
  line per combat and the session hit rate. Run on the Sep 20 session log
  (7 games): 29 dispatched+predicted combats, 11 scorable wrong-decision rows —
  0 hits, all misses were `W ≈100%` → actual LOST (systematic optimism, see
  tech-debt entry). Early-game rows were skipped as unreliable when a side's
  effective health *rose* inside the window (player re-resolution artifact).
- Tests: `cargo test --all-targets` 351 green (new: `format_pct` extreme/midrange
  tests), `cargo fmt` clean, clippy 0 warnings.

### Recent Changes (Sep 20 2026, bug fix — Fix 3)

**Win-Chances Fix 3: live odds always "L 100%" though offline replay was sane —
catch-up parser swallowed the local hero's FULL_ENTITY block - COMPLETE**

- Symptom (new real session after Fix 2): every combat logged
  `Combat odds vs ...: W 0.0% / T 0.0% / L 100.0% (8000 sims)`, while the Fix-2
  offline replay of that session's Power.log showed correct non-empty boards
  (loses legitimately only where the matchup is genuinely lopsided).
- Root cause (verified by line-exact live-semantics replay): `LogParser::parse_line`
  starved raw lines when `pending_lines` was non-empty — a queued close line was
  consumed and returned, but the CURRENT raw line was discarded instead of being
  re-queued. During catch-up (GameState + PowerTaskList interleaved) this displaced
  the local hero's `FULL_ENTITY - Creating ID=98` header (Power.log line ~506423 of
  the session's new game) and its whole tag block, so the hero entity never received
  its CONTROLLER tag. The sim mapper's `controller_id()` then fell back to a stale
  player entity id (23) that matched no minion (real controller = 8) → LOCAL board
  mapped empty for the WHOLE session; once the opponent's combat entities were
  revealed to one side, every trial was a loss (verified: two empty-board inputs
  simulate as ties, one-empty local board simulates as L 100% — exactly the report).
- Secondary: the +300 ms retry dispatched on a mid-scrub state (both boards noted
  ZONE=REMOVEDFROMGAME at the BOARD_VISUAL_STATE flip before re-population), so
  even malformed states got dispatched — the map step trivially queuing an
  empty/half input was the second gate missing.
- Fix 1 (log_parser.rs): when consuming a pending queue line, the current raw line
  is no longer discarded — it is re-queued behind so every line parses exactly once.
- Fix 2 (sim_mapper.rs): new `is_dispatch_ready` completeness gate — both sides need
  ≥1 board minion with attack and health > 0 for instant dispatch. The initial
  CombatStarted snapshot and every retry now defer structurally incomplete inputs
  into the pending loop; within the existing retry budget (300/900/2000 ms) waiting
  costs nothing, the LAST attempt ships whatever exists, and a true mapper error
  still resolves to GiveUp (silent hide). New `sim_input_summary()` prints one
  compact debug line at every dispatch:
  `Combat sim input vs Sneed: local 1 minions [BG32_236 2/2], hpLeft local = 40, opp 0 minions, hpLeft opp = 40, turn 1`
  (final budget-exhausted attempt ships with the same line). Example from the fixed
  pipeline on the session log: dispatch state at combat 1 maps
  `local 1 minions [BG32_236 2/2] hp 40 / opp hero BG21_HERO_030 hp 40` instead of
  the empty local board.
- Regression test `tests/parser_interleave_test.rs`: minimal catch-up block
  (FULL_ENTITY closing on a TAG_CHANGE line followed by the hero header) asserts the
  hero's FULL_ENTITY + CONTROLLER tag survive; replayed old parser loses it.
  New mapper dispatch-gate/summary tests; main.rs retry semantics tests extended
  (incomplete→retry within budget, incomplete on last attempt ships as-is).
- Verification: linear replay of the real session Power.log now maps the local hero
  `TB_BaconShop_HERO_44_SKIN_E` with controller 8 and a real local board (2/2 turn-1
  minion) at all three dispatch points (formerly: 0 minions both sides); opponent
  boards populate via their combat SHOW_ENTITY reveals and, when they arrive too
  late, are shipped only on the last retry. Simulated dispatch-ready combats produce
  winner-dominated odds that match an independent hand-check of the two mapped
  boards (e.g. turn 1: local 2/2 alone vs opp 3/3+2/2+3/3(ds)+1/4 → L 100%, correct).
  Note the mapped boards at dispatch reflect on-combat duplicate entities
  mid-reveal (same on-board-stat policy as the Fix-2 replay), not re-created
  shop-time boards — a known accepted limitation, not a regression.
- Verified: `cargo test` 350 total green (308 lib + 6 bin + 15 catchup + 16
  integration + 2 parser-interleave + 2 replay + 1 doc), `cargo fmt` clean,
  clippy 0 warnings. Openspec waived (win-chances wayfinder effort).

### Recent Changes (Sep 20 2026, bug fix — Fix 2)

**Win-Chances Fix 2: combat odds always "Tie 100%" — CARDTYPE values parsed as 0,
boards mapped empty - COMPLETE**

- Symptom (real game log): every combat logged `Combat odds vs ...: W 0.0% / T 100.0% /
  L 0.0% (8000 sims)` — every trial resolved as a tie because the mapper fed the
  sidecar two EMPTY boards.
- Root cause (replay evidence from the real session Power.log): `LogParser::parse_value`
  parsed enum tag values by name but fell back to `_ => 0`, so
  `tag=CARDTYPE value=MINION` (real logs write CardType as a NAME, verified:
  1574× MINION, 2586× ENCHANTMENT, 86× HERO, 72× HERO_POWER in the session log) stored
  CARDTYPE=0 on every entity. `sim_mapper::is_board_minion` requires
  `CARDTYPE == 4 (MINION)` → zero board minions on both sides → all ties. Zone/step
  values were already mapped correctly; the CARDTYPE names were not.
- Secondary root cause hit during the replay: `handle_full_entity`'s `is_bg_hero`
  string heuristic (`(BG… || TB_BaconShop_…) && contains("HERO")`) matched the hero
  POWER card (`BG22_HERO_007p`, CARDTYPE HERO_POWER) and linked it as the local
  player's hero entity/card — the sim would then validate an impossible hero card.
- Fix 1: `parse_value` now maps CardType enum names to their real ids
  (GAME=1, PLAYER=2, HERO=3, MINION=4, SPELL=5, ENCHANTMENT=6, WEAPON=7,
  HERO_POWER=10). BG-only type names seen in logs (BATTLEGROUND_SPELL/TRINKET,
  MOVE_MINION_HOVER_TARGET, GAME_MODE_BUTTON) stay unmapped (0) — no consumer needs
  them and they are never mistaken for minions/heroes (untracked-input policy).
- Fix 2 (controller.rs): `is_bg_hero` now requires the entity's CARDTYPE tag to say
  HERO (3); string match alone is insufficient. Hero powers can no longer be linked
  as heroes.
- Replay repro: new `tests/fixtures/power_log_battle_slice.log` (real-log slice,
  lines 1–20200 of the session, ~2.5 MB — same committed-fixture pattern as the
  Phase-1 fixtures) + `tests/replay_combat_test.rs`: feeds the slice through the
  production LogParser → GameController pipeline, emulates the pending-opponent
  retry cadence, and asserts (a) combat 1 maps a non-empty local board with exact
  on-board stats (BG36_345 3/3), (b) combat 3 (turn 3) maps BOTH boards non-empty
  with plausible stats (buff-aware: on-board numbers exceed buy-time base, e.g.
  BG35_814 9/9 grown from 6/6, BG26_817 10/4), correct hero cardIds and hpLeft for
  both sides, and the exact `BgsBattleInfo` schema shape the sidecar consumes.
- Diagnostic replay kept as `examples/diag_replay.rs` (feeds any Power.log through
  the pipeline and dumps every mapped combat snapshot — used to root-cause this).
- ATK/HEALTH buffs merge correctly from the parsed entity store: BG buffing writes
  ATK/HEALTH tag changes directly on the minion entity in real logs, so no
  enchantment-entity merge was needed (verified against the replay at turns 1–5).
- Verified: `cargo test` 342 total green (305 lib + 3 bin + 15 catchup + 16
  integration + 2 replay + 1 doc), `cargo fmt` clean, clippy 0 warnings. Openspec
  waived (win-chances wayfinder effort).

### Recent Changes (Sep 20 2026, bug fix)

**Win-Chances Fix 1: combat odds skipped — opponent player number resolves ~200ms too late - COMPLETE**

- Symptom (real game log): every combat logged `Skipping combat simulation (turn 1): opponent
  with player number 5 not found in game state` → `Odds TransientFailed` → odds panel hidden;
  ~190 ms later the log shows the `TAG_CHANGE Entity=607 tag=PLAYER_ID value=5` that would have
  fixed it.
- Root cause: at the `BOARD_VISUAL_STATE` shop→combat transition the opponent `BgPlayer` is
  keyed by a placeholder player number (its hero entity id); the real player number only arrives
  via the `PLAYER_ID` tag change right AFTER combat starts. `build_battle_input`'s
  `player_by_number(5)` fails on the first snapshot and the odds panel was silently hidden.
- Fix (main.rs only): failed snapshots now arm a `PendingCombatSim` and are retried on a timer
  — retries 300 ms / 900 ms / 2000 ms after combat start (4 attempts total). Retry loop lives
  in the log-processing loop (`tokio::time::timeout` around `rx.recv()`), so log lines keep
  flowing between attempts and each retry re-reads the exclusively-owned fresh `GameState` —
  no shared lock, no controller changes. The design deviates from a spawned-task retry loop
  only in placement: a spawned task cannot reach the controller's state (exclusively owned,
  no lock exists), and sharing it would violate the "no changes to the controller" constraint.
- Retry decision logic split into testable `attempt_pending_combat_sim` (pure snapshot→outcome;
  caller does dispatch/hide side effects) + `service_pending_combat_sim` (side effects).
  Pending sim is cancelled on `GameStarted` / `GameEnded` / `RecruitStarted` (combat over).
  Behavior otherwise unchanged: after exhaustion the existing silent transient-hide path fires;
  success path dispatches the same `run_simulation_task`.
- 3 new unit tests in main.rs: retry succeeds on attempt 2 once `player_number` 5 arrives;
  give-up after the 3-retry schedule; combat-start failure is `OpponentNotFound(5)`.
- Verified: `cargo test` 340 total green (305 lib + 3 bin + 15 catchup + 16 integration + 1),
  `cargo fmt` clean, clippy 0 warnings. Openspec waived (win-chances wayfinder effort).

### Recent Changes (Sep 21 2026, latest)

**Win-Chances Step 4: AppImage packaging of the sidecar (ticket-06 build impact) - COMPLETE**

- `Containerfile.appimage` now installs nodejs+npm in the build container (Fedora 40's
  `nodejs` = Node 20 — documented choice; runtime still needs the user's system Node ≥ 18),
  runs `npm ci --omit=dev` for `sidecar/` in its own lockfile-keyed caching layer, and
  copies `server.mjs`/`sim-worker.mjs`/package manifests + `node_modules/` + a bundled
  `firestone-cards.json` into `/appdir/usr/lib/battlegrounds-tracker/sidecar/`.
- Card DB is downloaded at build time from the Firestone CDN mirror
  (`static.zerotoheroes.com/data/cards/cards_enUS.gz.json`, ~3.4 MB plain JSON despite the
  .gz name — verified identical to the manually seeded cache: 36023/36023 card ids match)
  with a `node -e JSON.parse` truncation guard in both build paths.
- `sidecar/server.mjs` card-DB lookup: bundled file next to the script first (AppImage,
  offline-first), then the XDG cache copy (dev mode); the `ready` line now reports
  `cardsSource: "bundled"|"cache"`. Smoke-tested both paths (pong + ready line).
- `src/services/simulator.rs`: new pure, unit-tested `resolve_sidecar_dir()` —
  `BG_SIM_SIDECAR_DIR` → `$APPDIR/usr/lib/battlegrounds-tracker/sidecar/` (AppImage
  runtime-exports `$APPDIR`) → cargo-manifest `sidecar/` (dev). Empty env values are
  ignored. 4 new unit tests.
- `scripts/build-appimage.sh` (host build) got an equivalent sidecar bundle block for
  parity (npm ci + cards copy/download + parse check).
- Verified: `cargo test` 305 + 23 unit-passed across suites, clippy 0 warnings, fmt clean.
- Built AppImage via `scripts/build-appimage-container.sh` (docker): previous build 17.1 MB
  (17951224 bytes, pre-step-4 image from Apr), new build **24.4 MiB** (25532920 bytes).
  Sidecar bundle landed intact in the extracted AppDir (confirmed with `--appimage-extract`).

### Recent Changes (Sep 21 2026, previous)

**Win-Chances Step 3: OddsPanel + OddsViewModel (visible feature, ticket-03 spec) - COMPLETE**

- New `src/ui/odds_viewmodel.rs`: odds panel state machine — display states Idle/
  Pending/Result/SetupError/Hidden, phase (None/Recruit/Combat) drives dimming,
  minimize/restore booleans, `state_hash()` for the panel's change-detection timer.
  12 unit tests (updates, minimize persistence across combat reset, phase dimming,
  error states, hash stability).
- New `src/ui/panels/odds_panel.rs` (`OddsPanelWindow`): dedicated layer-shell panel per
  the ticket-03 spec — docked bottom-right of the game window above the leaderboard
  area (110 px reserved), header "Odds vs <opponent>" + minimize button, W/T/L numbers
  and a proportional color bar (green/tan/red from theme tokens), "{sims} sims"
  footer. Combat phase = full opacity; Recruit = last result dimmed (CSS `odds-dimmed`).
  Minimize/restore follows the theme's established pattern: minimize button on the
  panel → small `.restore-button-container` restore window at the same geometry;
  minimize state survives combat resets. Setup error renders the visible message;
  transient failures keep the panel hidden.
- New `OddsCommand` enum + `UiCommand::Odds` variant: `Computed { opponent_name,
  win_pct, tie_pct, loss_pct, sims }`, `TransientFailed { opponent_name }` (silent
  hide), `SetupFailed { message }` (visible message, deduped in the handler so it is
  surfaced once, not once per combat).
- `message_handler.rs`: routes `Odds` commands into the new `OddsViewModel`; restarts
  the odds state on Game Started/CombatStarted/RecruitStarted/Ended; hides on
  HearthstoneStopped and game end; `GeometryChanged` forwards geometry to the
  panel. `UiMessageHandler::new` now takes the odds window + viewmodel.
- `main.rs`: `run_simulation_task` now carries the UiMessage sender. Success keeps the
  info! log and emits `Computed`; `SimError` gains `is_setup_failure()`
  (NodeNotFound/SidecarMissing/Spawn/StartupTimeout) → `SetupFailed` with
  "Install Node.js for combat odds"; transient errors → `TransientFailed`. Snapshot
  build errors also emit `TransientFailed` so the panel hides for that combat.
- Tests: all green — 301 lib + 4 + 16 integration + 1 doc; clippy 0 warnings; fmt clean.
  Panel rendering itself needs a real game session for visual verification (placement,
  dimming, color bar proportions, minimize/restore).

### Recent Changes (Sep 21 2026)

**Win-Chances Step 2b: GameState → sim-input mapper + main.rs wiring (no UI) - COMPLETE**
- New `src/services/sim_mapper.rs`: `build_battle_input(state, next_opponent_number)` maps
  `GameState` into the sidecar's `BgsBattleInfo` shape. Board minions (zone PLAY, CARDTYPE
  MINION, player's controller) emit `entityId/cardId/attack/health (health − damage)/golden
  (Premium)/taunt/divineShield/poisonous/venomous/windfury/reborn/cleave/stealth`, ordered
  left→right by `ZonePosition`. Hero side: `hpLeft` = base_health − damage + armor,
  `tavernTier` from `BgPlayer.tavern_tier`, `heroPowers: []`, `questEntities: []`,
  `friendly` flag, `gameState.currentTurn` = bg_turn. Untracked fields (enchantments, hand,
  trinkets, globalInfo, validTribes) are omitted, not guessed; unrepresentable minions
  (no cardId/health tag) are dropped; structural incompleteness (no local player / no
  opponent / missing hero entity or card) is a typed `SimMapperError`.
- `main.rs`: persistent sidecar handle shared across combats
  (`Arc<tokio::sync::Mutex<SimulatorService>>` in `run_log_watcher`). On
  `StateChange::CombatStarted` (real-time only) the battle input is built inline from the
  exclusively-owned controller state (no lock held) and a spawned tokio task runs
  `simulate(input, 8000)` (perf policy ticket 08). Result logs
  `Combat odds vs <name>: W x% / T y% / L z% (8000 sims)`; sidecar/mapper errors are
  warn!/debug! and skip silently. UI panel remains step 3.
- Note: `next_opponent_id` in `CombatStarted` is the stable player number (1-8), which the
  mapper resolves via `player_by_number` to hero entity + controller-scoped board.
- Tests: 9 mapper unit tests (valid schema, ordering, error paths, minion omission) +
  1 real-sidecar end-to-end contract test (fixture → mapper → simulate; skipped when node
  or cached card DB missing). Example synthetic line:
  `Combat odds vs OpponentTest: W 100.0% / T 0.0% / L 0.0% (2000 sims)`.
- Full suite green (289 lib + 32 integration + 1 doc), `cargo fmt`, clippy 0 warnings.

### Recent Changes (Sep 21 2026, earlier)

**Win-Chances Step 2a: Simulator sidecar + SimulatorService (no UI/mapper wiring) - COMPLETE**
- New `sidecar/` (JavaScript, our own code — hearthlinux's unlicensed sidecar used as
  pattern reference only): `server.mjs` (JSON-lines over stdio: `ping`→`pong`,
  `simulate`→throttled partials + final aggregate result; worker pool via
  `node:worker_threads` — default 2, `BG_SIM_WORKERS` env, hard cap cores/2; trials
  sharded by parent, counts/damage sums pooled at the end; per-job watchdog at
  maxDuration+2s replies with partial shards and retires stuck workers; worker
  stdout/stderr captured so library logs can't corrupt the JSON channel) and
  `sim-worker.mjs` (per-shard driver over the library's `simulateBattle` generator,
  ~350 MB card DB per worker, tribes/anomalies re-init per request)
- Card-id validation in the sidecar BEFORE any trial runs: every hero/minion/
  enchantment cardId checked against the card DB (`~/.cache/battlegrounds-tracker/
  firestone-cards.json`, 7-day staleness warn) — unknown id → `error:` never a silent
  100%-loss garbage result (spike gotcha verified). Sidecar exits with explicit error
  line if the card DB file is missing.
- Defensive request mapping: `includeOutcomeSamples: false` (full-replay Spectator
  costs ~1/3 throughput), heroPowers forced-safe, `maxAcceptableDuration` passed
  through from request (default 4000 ms = 80% of the 5 s client readline budget)
- New `src/services/simulator.rs` (`SimulatorService`): lazily spawns
  `node sidecar/server.mjs` (`BG_SIM_NODE_PATH` override, typed `SimError::NodeNotFound`),
  5 s readline timeout per response line, restart-on-crash = one respawn+retry per
  request attempt, `kill_on_drop` so no node orphan survives the service, public
  surface: `ensure_running` / `ping` / `simulate(input, sims)` / `shutdown` (+ `pid()`
  for diagnostics) — NOT yet wired into main.rs/controller (steps 2b/3)
- Deviation from the brief (documented): the brief named the library's per-trial API
  as `simulateSingleCombat` — that function does not exist in pinned 1.1.724. We use
  the actually-exported `simulateBattle` generator (per-trial internally, yields
  partials for free)
- Spike gotcha re-confirmed in our validation loop: `BG_CS2_182` (the spike fixture's
  minion id!) is NOT in the current card DB — the spike's own results for that minion
  were silently-garbage; our sidecar now rejects such ids up front. Mapper (step 2b)
  must resolve current-season ids exclusively
- Tests: 11 unit tests — mock /bin/sh sidecars (ping, outcome, 200 ms readline timeout,
  crash→respawn verified via pidfile, drop→/proc reaped, missing node, missing script)
  + 4 contract tests against the REAL node sidecar (ping, 2000-sim result with
  percentages summing to 100, unknown-card error, drop→no orphan) that skip at runtime
  when node or the cached card DB is absent. Total: 280 lib + 31 integration tests
  green; cargo fmt; clippy 0 warnings

**Files Added/Modified:**
- `sidecar/package.json`, `sidecar/package-lock.json` — pin @firestone-hs/simulate-bgs-battle 1.1.724
- `sidecar/server.mjs`, `sidecar/sim-worker.mjs`, `sidecar/.gitignore` (node_modules)
- `src/services/simulator.rs` — new SimulatorService + SimError/SimOutcome + tests
- `src/services/mod.rs` — register `simulator` module
- `docs/tasks.md` — this entry

### Recent Changes (Sep 20 2026)

**Win-Chances Step 1: GameTag collision fix + tavern_tier population - COMPLETE**
- Fixed `GameTag::from_name` unknown-tag collapse: distinct unrecognized tag names now map
  to distinct `Unknown(Box<str>)` keys (was `Unknown(0)` for all, last-write-wins destroyed
  them in entity tag maps); numeric tag names now parse via `from_id`
- Added `Cleave`, `Stealth`, `Venomous`, `Attachment` variants (names CLEAVE/STEALTH/
  VENOMOUS/ATTACHMENT, ids 334/191/397/324) needed by the future combat simulator
- `BgPlayer.tavern_tier` is now populated from `PLAYER_TECH_LEVEL` tag changes via new
  `Controller::handle_tech_level_tag` (was dropped in the catch-all match arm)
- Removed `Copy` from `GameTag` (required for the data-carrying `Unknown` variant)
- Unit tests added: unknown-tag distinguishability, numeric tag-name parsing, combat
  keyword parsing, tech-level → tavern_tier, unknown tag persistence on entity

**Files Modified:**
- `src/core/game_tag.rs` - Unknown(Box<str>) variant, new keyword variants, from_name numeric fallback, tests
- `src/controller.rs` - handle_tech_level_tag, by-reference tag matches (no Copy), tests
- `tests/catchup_integration_test.rs` - clone tag for set_tag (no Copy)

### Recent Changes (Feb 21 2026)

**Opponents Panel Button Move to Control Bar - COMPLETE**
- Moved OP (Opponents Panel) toggle button from opponent list window to control bar
- OP button now appears to the right of the CG button in the turn/guide panel (top-right)
- Opponents list panel still opens on the top-left of the game window (unchanged)
- Added `opponents_panel_expanded()` and `set_opponents_panel_expanded()` to ControlBarWindow
- Added polling mechanism in main.rs to sync OP button state with opponent list visibility
- Panel auto-expands when new game starts (via `reset_opponents_panel()`)

**Files Modified:**
- `src/ui/panels/control_bar.rs` - Added OP button, opponents_expanded state, related methods
- `src/ui/panels/opponent_list.rs` - Removed toggle button from UI, added `set_expanded()` method
- `src/main.rs` - Added polling for OP button state, reset calls for new games

**Session Stats Feature Removal (openspec: remove-session-stats) - COMPLETE**
- Removed session stats UI panel (`SessionPanel`) and viewmodel (`SessionViewModel`)
- Removed `show_session_panel` config option
- Removed `SessionStats` struct and `get_session_stats()` from database
- Deleted `openspec/specs/session-stats/` and `openspec/specs/session-panel/` directories
- Updated `config-persistence` spec to reflect removal of `show_session_panel`

**SQLite Database Removal - COMPLETE (Feb 21 2026)**
- Removed SQLite database entirely (rusqlite dependency removed)
- Removed `SessionCommand` from viewmodel system (was only used for database recording)
- Games are no longer recorded to any persistent storage
- All 291 tests passing, clippy clean

**Files Deleted:**
- `src/ui/panels/session.rs`
- `src/ui/session_viewmodel.rs`
- `src/data/database.rs` - SQLite database module

**Files Modified:**
- `src/main.rs` - Removed session panel/viewmodel imports, database initialization, GameRecorded message
- `src/ui/mod.rs` - Removed session_viewmodel module and SessionCommand re-export
- `src/ui/panels/mod.rs` - Removed session module
- `src/ui/viewmodel.rs` - Removed SessionCommand enum and UiCommand::Session variant
- `src/ui/message_handler.rs` - Removed database field, session_id, handle_session method
- `src/data/mod.rs` - Removed database module and exports
- `src/lib.rs` - Removed Database, GameRecord, Session re-exports
- `src/data/config.rs` - Removed show_session_panel field
- `Cargo.toml` - Removed rusqlite dependency

### Recent Changes (Feb 20 2026)

**Composition Guides Minimize/Restore (openspec: composition-guide-minimize) - COMPLETE**
- Added minimize button to composition guides header row
- Created restore button window (layer-shell overlay at bottom-right)
- Minimized state is independent of visibility (external show/hide preserves minimized state)
- Clicking minimize button collapses panel to small restore button
- Clicking restore button brings back full panel
- Both windows track same geometry (follow Hearthstone window position)
- Viewmodel-driven state with timer-based visibility coordination

**Files Modified:**
- `src/ui/composition_viewmodel.rs` - Added `minimized` field and methods
- `src/ui/panels/composition_guides.rs` - Added minimize button, restore button window, visibility coordination

### Recent Changes (Feb 18 2026)

**Session Tracking (openspec: session-tracking) - REMOVED**
- Originally implemented SQLite database for game/session persistence
- Session stats UI was removed (openspec: remove-session-stats)
- SQLite database was subsequently removed entirely (Feb 21 2026)
- Config persistence with JSON (XDG_CONFIG_HOME) still active
- GameController still has `hero_card_id` and `duration_secs` in GameEnded (for potential future use)

**Files Added (later removed):**
- `src/data/mod.rs` - Data module exports (still exists, but database removed)
- `src/data/database.rs` - SQLite database operations (REMOVED Feb 21 2026)
- `src/data/config.rs` - Config persistence (still exists)
- `src/ui/session_viewmodel.rs` - Session statistics ViewModel (REMOVED)
- `src/ui/panels/session.rs` - Session stats panel (REMOVED)

### Recent Changes (Feb 15 2026)

**GameController Extraction (openspec: extract-game-controller)**
- Extracted game logic from main.rs into dedicated `GameController` module
- Created `src/controller.rs` (1142 lines) with:
  - `StateChange` enum - UI-neutral events emitted by controller
  - `GameController` struct - owns `GameState`, processes `LogEvent`s
  - 17 unit tests covering all major functionality
- Reduced main.rs by ~500 lines (from ~1380 to ~880 lines)
- Controller handles: phase transitions, game end detection, player/opponent tracking,
  hero selection, turn counting, catchup mode suppression
- main.rs now uses `process_and_dispatch()` adapter to convert `StateChange` → `UiMessage`
- All 229 tests passing, clippy clean

**Pre-Refactor Test Coverage (openspec: pre-refactor-test-coverage)**
- Added 22 new unit tests to `game_state.rs` for GameController extraction preparation
- Coverage improved: `game_state.rs` from 59.9% (88/147 lines) to 98.6% (145/147 lines)
- Test groups added:
  - Accessor method tests (entities, game_entity_id, local_player_id, account_ids)
  - Player lookup method tests (local_player_mut, player_by_number_mut)
  - Merge player logic tests (10 tests for deduplication edge cases)
  - Opponent names tests (exclusion, deduplication)
- Ready to proceed with GameController extraction (Priority 1 tech debt)

### Recent Bug Fixes (Feb 15 2026)

**Hero Picker Not Showing During Catchup Mode (FIXED)**
- Root cause: During catchup (starting tracker mid-game), `HeroSelected` fires before API response arrives
  - `HeroChoicesAvailable` fires → sets choices, starts API request, panel visible
  - `HeroSelected` fires shortly after (hero already selected in log) → calls `vm.clear()`, wiping choices
  - `HeroGuidesLoaded` arrives from API → tries to set guides but choices are empty
- Fix: Added `hero_selected_pending` flag to `HeroPickingViewModel`
  - When `HeroSelected` fires while still loading, mark it pending instead of clearing
  - `set_guides()` and `set_stats()` check the flag and auto-hide panel after data arrives
  - Panel stays visible during API wait, then hides automatically
- Files modified:
  - `src/main.rs:363-376` - Check `is_loading()` before clearing, call `mark_hero_selected()` if loading
  - `src/ui/hero_picking_viewmodel.rs` - Added `hero_selected_pending` field, `mark_hero_selected()`, updated `set_guides()`/`set_stats()`/`clear()`
- Added 4 unit tests for the catchup timing scenario
- All 233 tests passing, clippy clean

**Issue #11: Screenshots Captured but Popup Shows \"No Screenshot Available\" (FIXED)**
- Root cause: Player ID mismatch between screenshot capture and opponent list
- Screenshots used `NextOpponentPlayerId` (1-8 player numbers)
- Opponent list used hero entity IDs (like 218, 125, 110) as `player_number`
- Fix 1: Added `opponent_list.update_screenshot()` call after screenshot save (main.rs:467)
- Fix 2: Modified `update_opponents()` to preserve screenshot paths (opponent_list.rs:170-200)
- Fix 3: Added `GameTag::PlayerId` handler to map hero entities to real player numbers (1-8)
- Fix 4: Extract and use PLAYER_ID tag in FullEntity when creating placeholder players
- Now screenshots can be properly matched when hovering over opponents

**Issue #15: Opponent List Shows Duplicate Entries (FIXED)**
- Root cause: Player data from multiple sources wasn't being properly merged
  - `LogEvent::Player` creates entries with `player_number` 1-10 but NO `hero_entity_id`
  - `PlayerLeaderboardPlace` tag creates entries WITH `hero_entity_id` but initially
    wrong `player_number` (set to entity_id like 152, 182)
  - When `PLAYER_ID` tag arrives later, it fixes the player_number, but now TWO entries exist
- Fix 1: Rewrote `add_player()` to merge by `hero_entity_id` first, then by valid `player_number` (1-8)
- Fix 2: Added `merge_player()` helper that prefers valid player_number over entity_id-based numbers
- Fix 3: Modified `opponent_player_numbers_by_leaderboard()` to deduplicate at query time using HashMap
- Fix 4: Added `opponent_names()` method for deduplicated player name lookup
- Fix 5: Updated main.rs to use `opponent_names()` instead of iterating all players
- Code review: Applied rust-skills optimizations (entry API, with_capacity for HashMap)

**Issue #10: Hero Picker and Opponent List Panel Overlap (FIXED)**
- Moved opponent list from left side to right side of screen
- Changed layer-shell anchors from `Left` to `Right` in `OpponentListWindow`
- Screenshot popup now positions at top-center of game window (not monitor center)
- Added `GameGeometry` type alias and `get_game_geometry()` method
- Resized popup window from 400x250 to 1616x500 for 1600x450 screenshots

**Issue #13: Overlay Vanishing Mid-Game (FIXED - Final Fix Feb 17 2026)**
- Original root cause: False positive game-end detection from leaderboard position
- Leaderboard positions 5-8 are NOT elimination, just lower ranking during game
- Final fix: Changed to health-based detection:
  - Win: Player in 1st place AND 7 opponents have `effective_health <= 0`
  - Loss: Local player's `effective_health <= 0` (via damage tag)
- Added `truly_eliminated_players_count()` method to count dead players

**Files Modified:**
- `src/core/game_state.rs` - Rewrote `add_player()`, added `merge_player()`, `opponent_names()`, optimized `opponent_player_numbers_by_leaderboard()`
- `src/ui/panels/opponent_list.rs` - Preserve screenshot paths, right-side positioning
- `src/ui/panels/opponent_board_popup.rs` - Popup sizing
- `src/main.rs` - PLAYER_ID handling, use `opponent_names()` for deduplicated names

## Phase 1: Foundation (Log parsing + basic game state)

### 1.1 Project Setup
- [x] Install Rust toolchain
- [x] Initialize Cargo.toml with dependencies
- [x] Create module structure (core/, services/, etc.)
- [x] Setup logging (tracing crate)

### 1.2 Log Watching
- [x] Implement LogWatcherService
- [x] Handle log rotation
- [x] Test with mock file changes
- [x] Add integration test with real Power.log

### 1.3 Log Parser
- [x] Define LogEvent enum
- [x] Implement regex patterns
- [x] Handle CREATE_GAME
- [x] Handle TAG_CHANGE
- [x] Handle FULL_ENTITY / SHOW_ENTITY
- [x] Handle BLOCK_START / BLOCK_END
- [x] Unit tests for each event type

### 1.4 Entity System
- [x] Define Entity struct
- [x] Define GameTag enum
- [x] Implement EntityManager
- [x] Implement tag queries
- [x] Unit tests for entity operations

### 1.5 Game State
- [x] Define GameState struct
- [x] Define BgPhase enum
- [x] Implement phase detection logic
- [x] Wire up to LogParser events
- [x] Integration test: full game parsing

### Review
- [x] Review code against rust-skills/SKILLS.md

---

## Phase 1 Acceptance Criteria
- [x] Can detect game start/end
- [x] Can track current turn number
- [x] Can identify hero selection phase
- [x] Can track player health changes
- [x] Can detect combat start/end
- [x] Unit test coverage > 80% (91.18% library coverage, verified Feb 09 2026)

## Completed (Feb 08 2026)
- Fixed borrow checker error in main.rs (FullEntity match arm)
- Fixed all compiler warnings via cargo clippy --fix
- All 22 tests passing
- Completed rust-skills/SKILLS.md code review
  - Added PartialEq derive to Entity struct
  - Added safety comments for unwrap() calls
  - Changed bare unwrap() to expect() with explanations
- Implemented player health tracking (main.rs handle_event)
  - Hero entity linking via CONTROLLER tag
  - Damage/Armor tracking via TagChange events
- Added 6 unit tests for BgPlayer health tracking (28 total tests now)
  - test_bg_player_effective_health
  - test_bg_player_set_damage_returns_health
  - test_bg_player_set_armor_returns_health
  - test_player_by_hero_entity
  - test_player_by_hero_entity_mut
  - test_player_by_entity_mut

## Completed (Feb 09 2026)
- Fixed turn counter showing wrong value (showed raw TURN tag instead of BG turns)
  - Added `bg_turn` field to GameState for Battlegrounds-specific turn counting
  - Hearthstone TURN tag counts each phase (recruit+combat) separately
  - BG turn now increments only when entering recruit phase (after hero selection or combat)
  - Turn 1 = first recruit, Turn 2 = after first combat, etc. (matches in-game display)
  - Added `increment_bg_turn()` method and unit test `test_bg_turn_increment`
  - Total 68 tests now (55 unit + 13 integration)
- Fixed GameEntity TAG_CHANGE parsing (regex and unwrap_or(1))
  - Updated regex to match `Entity=GameEntity` (not just numeric or [bracket] entities)
  - Added unwrap_or(1) to map GameEntity to entity_id 1
- Fixed trim_start() for log line content extraction
- Added debug logging for important tag changes (Step, BoardVisualState, etc.)
- Added 2 unit tests for GameEntity parsing (30 total tests now)
  - test_parse_game_entity_tag_change
  - test_parse_board_visual_state
- Verified phase detection now works:
  - Phase: Hero Selection (STEP=BEGIN_MULLIGAN)
  - Phase: Combat (BOARD_VISUAL_STATE=2)
  - Phase: Recruit (BOARD_VISUAL_STATE=1)
- Implemented automatic log path discovery (fix-log-path-discovery change)
  - Added `find_newest_log_folder()` to find newest Hearthstone_* session folder
  - Added `get_logs_base_paths()` for known install paths (Bottles, Steam/Proton)
  - Updated `default_log_path()` to auto-discover logs
  - Added 5 new unit tests (35 total tests now)
  - Tracker now works without CLI argument, auto-finds newest session
- Added comprehensive integration tests with real Power.log fixture
  - Extended log_parser.rs to handle `GameState.DebugPrintPower()` lines
  - Created tests/fixtures/power_log_bg_sample.log (~647KB, 5500 lines)
  - Added 13 integration tests (48 total tests now):
    - CREATE_GAME, GameEntity, Player detection
    - FULL_ENTITY, SHOW_ENTITY, TAG_CHANGE parsing
    - BLOCK_START/BLOCK_END detection
    - BG phase detection (BEGIN_MULLIGAN)
    - Player tech level tracking
    - BG-specific content detection
    - Event order and performance validation
- Verified test coverage: 91.18% library coverage (excluding main.rs binary)
  - 67 tests total (54 unit + 13 integration)
  - src/core/entity.rs: 88% (44/50 lines)
  - src/core/game_state.rs: 78% (49/63 lines)
  - src/core/game_tag.rs: 100% (60/60 lines)
  - src/services/log_parser.rs: 100% (126/126 lines)
  - src/services/log_watcher.rs: 85% (83/98 lines)
- Phase 1 acceptance criteria complete - ready for Phase 2 (GTK4 Overlays)

## Phase 2: GTK4 Overlay System (IN PROGRESS)

### 2.1 GTK4 Infrastructure (COMPLETE)
- [x] Tasks 1.1-1.3: Dependencies and project setup
- [x] Tasks 2.1-2.5: GTK4 application shell with tokio integration
- [x] Tasks 3.1-3.5: ViewModel infrastructure with async-channel
- [x] Tasks 4.1-4.4: Overlay window (Wayland via gtk4-layer-shell)
- [x] Tasks 5.1-5.6: Panel system (Panel trait, PanelContainer, CSS)
- [x] Tasks 6.1-6.6: Turn counter panel

### 2.2 Integration (COMPLETE)
- [x] Task 7.1: Wire up channel receiver to update ViewModel and panels
- [x] Task 7.2: Connect game state changes to channel sender

### 2.3 Manual Testing (COMPLETE)
- [x] Task 7.3: Manual test - overlay appears on Wayland with transparency
- [x] Task 7.4: Manual test - turn counter updates in real-time during game
- [x] Task 7.5: Update project tasks.md with Phase 2 completion status
- [x] Fixed turn counter off-by-one bug (commit 5fc8144)

### 2.4 Mid-Game Start Support (COMPLETE)
Read existing log file to reconstruct game state when tracker starts mid-game.

- [x] Task 8.1: Add `read_existing_log()` function to LogWatcher
  - Read entire file from start (not just tail)
  - Find most recent `CREATE_GAME` marker
  - Return lines from that point forward
- [x] Task 8.2: Parse historical lines to reconstruct GameState
  - Process all events from CREATE_GAME to current position
  - Rebuild entity states, turn count, phase, players
- [x] Task 8.3: Sync UI with reconstructed state
  - Send appropriate UiMessages to bring UI up to date
  - Handle case where no game is in progress
- [x] Task 8.4: Add startup mode flag
  - `--from-start` or similar to force reading from beginning
  - Default behavior: try to find current game, then watch for new lines
- [x] Task 8.5: Unit tests for mid-game reconstruction
  - Test with fixture log at various game states
  - Test with no active game in log

### 2.5 Hearthstone Window Detection (COMPLETE)
Detect when Hearthstone is running/focused to show/hide overlay appropriately.

- [x] Task 9.1: Research window detection approaches
  - Chose `/proc/*/cmdline` scanning as simplest cross-compositor approach
  - Detects Wine/Proton processes running Hearthstone.exe
- [x] Task 9.2: Implement process detection (simplest approach)
  - WindowDetector service in `src/services/window_detector.rs`
  - Polls every 2 seconds (configurable)
  - Case-insensitive matching for "Hearthstone.exe"
- [x] Task 9.3: Auto-show/hide overlay based on Hearthstone state
  - Overlay starts hidden
  - Shows when Hearthstone detected, hides when stopped
  - Events forwarded via async-channel to GTK4 main loop
- [ ] Task 9.4: (Deferred) Window focus detection
  - Would require compositor-specific code or X11 integration
  - Added to open-issues.md for future consideration
- [x] Task 9.5: Unit/integration tests
  - 6 unit tests with mock /proc filesystem
  - All tests passing (100 total tests)

### 2.6 Pin Overlay to Window (COMPLETE)
Position overlay over Hearthstone window instead of full-screen.

**OpenSpec Change:** `pin-overlay-to-window`

- [x] Task 1.1-1.3: Dependencies - x11rb crate, x11_geometry.rs module
- [x] Task 2.1-2.5: X11 window detection (XWayland) - find Hearthstone window by WM_CLASS
- [x] Task 3.1-3.5: Geometry events - WindowGeometry struct, GeometryChanged/Lost events
- [x] Task 4.1-4.4: Overlay positioning - margins-based positioning, update_geometry()
- [x] Task 5.1-5.4: Integration - UiMessage variants, main.rs wiring, logging
- [x] Task 6.1-6.6: Testing and documentation

**Verified (Feb 10 2026):**
- Overlay appears when Hearthstone detected
- Positions correctly at top-left corner of game window
- Moves with Hearthstone window when repositioned
- Works correctly on both monitors (multi-monitor support)
- Turn counter visible and click-through
- 107 tests passing, clippy clean

### Commits
- 5cb702b: feat(ui): implement GTK4 overlay system (Tasks 1-6)
- 7c179f1: feat(ui): integrate GTK4 app with tokio runtime (Task 2.5)
- 7e94059: fix(ui): make overlay click-through using empty input region
- 5fc8144: fix(turn-counter): fix off-by-one bug in turn counting

---

## Phase 3: API Integration (COMPLETE)

**Goal:** Fetch and display HSReplay/Tier7 statistics for hero picking.

**Status:** Hero picking complete and verified (Feb 14 2026). Quest/Trinket picking moved to Phase 5.

**OpenSpec Change:** `hero-picking-stats`

### Groups 1-7: API Infrastructure (COMPLETE - Feb 10 2026)
- [x] HTTP client with retry logic and caching
- [x] OAuth token management for HSReplay
- [x] Trial token support for non-premium users
- [x] HSReplay/Tier7 API client (get_hero_pick_stats, get_hero_guides)
- [x] Card database integration (HearthstoneJSON)
- [x] Hero detection in log parser (HeroChoicesAvailable, HeroSelected events)

### Group 8: HeroPickingViewModel (COMPLETE - Feb 10 2026)
- [x] Create `src/ui/hero_picking_viewmodel.rs`
- [x] HeroChoiceDisplay struct (entity_id, card_id, dbf_id, name, stats)
- [x] HeroStatsDisplay struct (tier, avg_placement, pick_rate, tier_letter)
- [x] State management (set_choices, set_stats, clear, visibility)
- [x] Sorting by placement and tier
- [x] 16 unit tests for viewmodel

### Group 9: HeroPickingPanel UI (COMPLETE)
- [x] Create `src/ui/panels/hero_picking.rs` implementing Panel trait
- [x] GTK4 widget layout (GtkBox with horizontal rows for each hero)
- [x] Tier color coding (S=gold, A=green, B=blue, C=orange, D=red)
- [x] Loading and error state display
- [x] CSS styling

### Group 10: Integration and Wiring (COMPLETE)
- [x] UiMessage variants for hero picking
- [x] Wire hero detection events to UI channel
- [x] Wire API client initialization (HSReplayClient + CardDatabase)
- [x] Connect viewmodel to panel
- [x] Trigger API call on HeroChoicesAvailable
- [x] Spawn async task to fetch stats without blocking

### Group 11: Testing and Documentation (COMPLETE)
- [x] Manual tests with live game (verified by user Feb 14 2026)
- [x] Run rust-skills code review (Feb 11 2026)
- [x] Update documentation

### Phase 3 Acceptance Criteria
- [x] Hero stats display during hero selection (verified by user Feb 14 2026)
- [x] Graceful handling of API errors

### Deferred to Phase 5
- [ ] Quest stats display when quests offered
- [ ] Trinket stats display when trinkets offered
- [ ] Stats filtered by MMR range
- [ ] Caching for repeated requests

### Test Count
- 160 tests total (129 unit + 16 integration + 15 catchup)

### Bug Fixes (Feb 13 2026)
- Fixed HSReplay API deserialization error: `favorable_tribes` field can be `null`
  - `#[serde(default)]` only handles missing fields, not explicit `null` values
  - Added custom deserializer `deserialize_nullable_vec` to handle both cases
  - Added 3 unit tests for nullable, empty, and populated `favorable_tribes`

- Fixed hero guides not displaying (showing `--` instead of guide text)
  - Root cause: Viewmodel hero choices had `dbf_id: None` because `resolve_dbf_ids` was never called
  - Guides/stats are keyed by DBF ID but couldn't match to choices without DBF IDs
  - Added `UiMessage::HeroDbfIdsResolved` to send card_id → dbf_id mapping from API task
  - Added `set_dbf_id_for_card()` method to HeroPickingViewModel
  - UI handler now sets DBF IDs before stats/guides arrive

- Improved hero guide text display
  - Removed 80-character truncation - now shows full guide text
  - Increased panel width from 200px to 320-400px for better readability
  - Increased `max_width_chars` from 40 to 50 for better text wrapping

### UI Improvements (Feb 14 2026)
- Moved turn tracker overlay from top-left to top-right corner
  - Refactored PanelContainer from Fixed layout to GTK Overlay with alignment regions
  - Added `PanelPosition` enum (TopLeft, TopRight, BottomLeft, BottomRight)
  - Turn counter now uses `PanelPosition::TopRight`, hero picking uses `PanelPosition::TopLeft`
  - Better separation of concerns - panels don't need absolute coordinates

### Bug Fixes (Feb 14 2026)
- Fixed overlay not hiding when BG game ends
  - Root cause: Game end detection compared `entity_id` against `local_player_id` (player entity)
    but `PlayerLeaderboardPlace` is set on **hero entities**, not player entities
  - Also: Local player identification used `player_id == 1` heuristic, which is wrong in BG
    where player IDs can be 7, 15, etc. (the actual local player has real account IDs)
  - Fix 1: Identify local player by checking for non-zero `account_hi`/`account_lo`
  - Fix 2: Link hero entity to local player when `HeroSelected` event fires
  - Fix 3: Check `hero_entity_id` instead of `local_player_id` in game end detection
  - Now correctly sends `GameEnded` message when local player gets 1st place or is eliminated (5th-8th)

- Fixed overlay showing for old finished games during catchup
  - Root cause: `HeroSelected` event fires many times during a game (for various hero entities)
    which was overwriting the `hero_entity_id` with non-player heroes
  - When tracker started after game ended, the final `hero_entity_id` didn't match the
    `PlayerLeaderboardPlace` entity, so game end was never detected during catchup
  - Fix: Only link `hero_entity_id` during `HeroSelection` phase
  - Later `HeroSelected` events (for other heroes in game) are now ignored
