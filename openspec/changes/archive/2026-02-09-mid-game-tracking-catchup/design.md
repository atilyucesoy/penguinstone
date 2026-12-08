## Context

The Battlegrounds Tracker currently watches the Power.log file using `LogWatcher::watch()` which tails new lines from the end of the file (`SeekFrom::Start(metadata.len())`). When a user starts the tracker while a game is already in progress, all prior game events are missed—resulting in incorrect turn count, unknown phase, and missing player data.

**Current data flow:**
```
Power.log → LogWatcher (tail) → LogParser → GameState → UiSender → GTK4 UI
```

**Key files:**
- `services/log_watcher.rs` - File watching, starts from EOF
- `services/log_parser.rs` - Line parsing to LogEvent
- `core/game_state.rs` - State management (BgPhase, turn, players)
- `ui/viewmodel.rs` - UiMessage channel to UI

## Goals / Non-Goals

**Goals:**
- Tracker displays accurate game state when started mid-game
- Seamless transition from catchup mode to live-tail mode
- Fast parsing of large log files (target: <1s for 10MB log)
- UI receives complete state after catchup completes

**Non-Goals:**
- Historical game statistics (multiple past games in same log)
- Log file rotation handling (only current session)
- Real-time progress indicator during catchup (v1 will block briefly)
- Persistence of reconstructed state across tracker restarts

## Decisions

### Decision 1: Scan-backward for CREATE_GAME marker

**Choice:** Read file from end, scan backward in chunks until `CREATE_GAME` is found.

**Rationale:** Power.log files can be 10-50MB. Reading from the start would parse many irrelevant old games. Scanning backward finds the latest game quickly.

**Alternatives considered:**
- Read entire file: Too slow for large logs, parses irrelevant data
- Index file on first run: Adds complexity, stale on restart
- Regex search entire file: Still reads whole file into memory

**Implementation:** New `find_latest_game_position(path: &Path) -> io::Result<Option<u64>>` function in `log_watcher.rs`.

### Decision 2: Two-phase LogWatcher startup

**Choice:** `LogWatcher::watch()` gains a new `catchup` parameter or internal logic that:
1. Finds latest CREATE_GAME position
2. Reads and emits all lines from that position to EOF
3. Switches to tail mode for new lines

**Rationale:** Keeps the API simple—callers don't need to manage separate catchup logic.

**Alternatives considered:**
- Separate `LogWatcher::catchup()` method: Requires coordination between two methods
- External catchup before watch: Duplicates file handling code
- Always read from start: Breaks existing tail behavior when game not in progress

### Decision 3: Batch state reconstruction in GameState

**Choice:** `GameState` processes historical events identically to live events. No special "catchup mode" in GameState.

**Rationale:** The existing `LogParser` + `GameState` event handling is deterministic. Replaying historical events produces correct state.

**Alternatives considered:**
- Snapshot/restore from state file: Complex, versioning issues
- Summary log format: Hearthstone doesn't produce one
- Differential state updates: Same complexity, no benefit

### Decision 4: Catchup completion signal via UiMessage

**Choice:** New `UiMessage::CatchupComplete { turn: u32, phase: BgPhase }` sent after all historical events processed, before switching to tail mode.

**Rationale:** UI can show "Catching up..." state, then refresh fully when catchup completes.

**Alternatives considered:**
- Poll GameState directly: Requires additional sync mechanism
- No signal: UI flickers through intermediate states
- Callback function: Less composable than message channel

### Decision 5: Performance optimization for large logs

**Choice:** Use `BufReader` with 64KB buffer, avoid regex compilation per-line (already using `lazy_static`), process in streaming fashion.

**Rationale:** Current `LogParser` already uses compiled regexes. Main bottleneck is IO, which BufReader handles well.

**Alternatives considered:**
- Memory-map the file: Platform-specific, minimal gain for line parsing
- Parallel parsing: Log events are sequential, ordering matters
- Skip non-Power lines early: Already done in `parse_line()`

## Risks / Trade-offs

| Risk | Mitigation |
|------|------------|
| Large log file causes noticeable delay | Scan backward limits work; target <1s for 10MB |
| Corrupted log causes crash | Wrap parsing in error handling, skip bad lines |
| Log file doesn't contain CREATE_GAME | Return early, behave as "no game in progress" |
| File changes during catchup scan | Lock-free tail handles this; catchup is best-effort |
| Multiple CREATE_GAME in rapid succession | Always use latest (nearest to EOF) |

## Migration Plan

1. Add `find_latest_game_position()` to `log_watcher.rs`
2. Modify `watch_task()` to call catchup logic on startup
3. Add `UiMessage::CatchupComplete` variant
4. Update `ui/viewmodel.rs` to handle new message
5. No breaking API changes—existing callers unaffected

## Open Questions

1. **Progress indication:** Should we emit partial state updates during catchup, or wait until complete?
   - **Initial decision:** Wait until complete (simpler, avoids UI flicker)
   - **Future:** Could emit progress percentage for very large files

2. **Test strategy:** How to test with realistic log files?
   - **Answer:** Use fixture files from real game sessions, anonymized
