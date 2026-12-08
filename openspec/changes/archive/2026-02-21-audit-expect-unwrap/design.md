## Context

The codebase currently has `expect()` and `unwrap()` calls that could panic in production. While most are in startup code where failures are unrecoverable anyway, one critical call exists in a hot path (`main.rs:1230`) that could crash the application during normal gameplay.

**Current state:**
- 4 `expect()` calls in `main.rs` (3 startup, 1 hot path)
- 1 `expect()` call in `log_parser.rs` (invariant check)
- 10 `unwrap()` calls on `Regex::new()` in `lazy_static!` blocks
- 1 `expect()` call in `api/client.rs` (HTTP client creation)

## Goals / Non-Goals

**Goals:**
- Eliminate potential panics in hot paths (code that runs during gameplay)
- Document invariants for startup `expect()` calls that can't reasonably fail
- Improve code clarity around error handling patterns

**Non-Goals:**
- Changing test code `expect()`/`unwrap()` calls (tests should panic on failure)
- Adding complex error recovery for truly unrecoverable startup failures
- Changing the application's fundamental error handling strategy

## Decisions

### Decision 1: Hot Path Panic (main.rs:1230)

**Problem:** `u32::try_from(controller.state().bg_turn()).expect("bg_turn should never be negative")`

**Options considered:**
1. Keep `expect()` - relies on invariant that should hold
2. Use `saturating_as()` - silently coerce negative to 0
3. Use `.max(0) as u32` - explicit floor at 0 with defensive logging

**Decision:** Option 3 - Use `.max(0) as u32`

**Rationale:** 
- A negative turn number is a bug in game state tracking, not a fatal error
- Crashing the overlay during gameplay is worse than potentially incorrect turn tracking
- The `.max(0)` pattern makes the defensive behavior explicit
- No logging needed - if this ever triggers, it would be visible in turn display

### Decision 2: Invariant Check (log_parser.rs:245)

**Problem:** `self.current_entity.take().expect("current_entity was Some")`

**Options considered:**
1. Keep `expect()` - code structure guarantees `Some`
2. Use `let Some(entity) = ... else { warn!(); return None }` - defensive
3. Use `?` operator with custom error type

**Decision:** Option 1 - Keep `expect()` but improve message

**Rationale:**
- The `expect()` is inside `if let Some(ref mut pending) = self.current_entity` block
- The only way this could panic is memory corruption or threading bug (neither applies)
- Comment already explains safety guarantee
- Defensive return would silently drop entities, causing harder-to-debug issues

### Decision 3: Regex Compilation (log_parser.rs:108-170)

**Problem:** 10 `unwrap()` calls on `Regex::new()` in `lazy_static!`

**Options considered:**
1. Keep `unwrap()` - regexes are compile-time constants
2. Change to `expect()` with message - documents intent
3. Use `once_cell::Lazy` with `expect()` - modern pattern

**Decision:** Option 2 - Change to `expect("invalid regex")` 

**Rationale:**
- These are hardcoded regex patterns that are tested
- If they fail, it's a developer error (typo in regex)
- `expect()` with a clear message documents this is intentional
- Not worth adding `once_cell` dependency for style preference

### Decision 4: Startup expect() Calls

**Problem:** 3 `expect()` calls in `main.rs` startup (lines 60, 150, 895)

**Decision:** Keep as-is with improved messages

**Rationale:**
- Log file creation failure: filesystem issue - can't log the error anyway
- Tokio runtime failure: fundamental runtime failure - nothing we can do
- GTK display failure: no display = can't show anything anyway
- These are truly unrecoverable - panicking with clear message is appropriate

### Decision 5: HTTP Client Creation (client.rs:86)

**Decision:** Keep as-is

**Rationale:**
- TLS initialization failure means we can't make HTTPS requests
- No fallback is possible (HSReplay requires HTTPS)
- Error message is already descriptive

## Risks / Trade-offs

| Risk | Mitigation |
|------|------------|
| Silent failures instead of crashes | Only applied to non-critical hot paths where continuing is better than crashing |
| Invariant violations go unnoticed | Kept `expect()` where invariants should never be violated |
| Inconsistent error handling patterns | Documented reasoning for each decision |

## Summary of Changes

| Location | Current | New | Type |
|----------|---------|-----|------|
| `main.rs:1230` | `.expect()` | `.max(0) as u32` | Fix hot path panic |
| `log_parser.rs:108-170` | `.unwrap()` (x10) | `.expect("invalid regex")` | Document intent |
| `log_parser.rs:245` | `.expect(msg)` | Keep as-is | Already correct |
| `main.rs:60,150,895` | `.expect(msg)` | Keep as-is | Startup, unrecoverable |
| `client.rs:86` | `.expect(msg)` | Keep as-is | Startup, unrecoverable |
