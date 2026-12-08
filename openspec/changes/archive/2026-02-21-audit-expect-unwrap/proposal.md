## Why

The codebase contains `expect()` and `unwrap()` calls in production code paths that could cause panics and crash the application. The tech-debt audit identified 4 critical panicking calls in hot paths and 10 regex `unwrap()` calls at startup. Addressing these improves reliability and prevents user-facing crashes.

## What Changes

- Replace `expect()` calls in hot paths with defensive alternatives (saturating conversions, early returns with warnings)
- Replace `expect()` calls at startup that can't fail in practice with clearer `expect()` messages documenting invariants
- Audit `unwrap()` calls in `lazy_static!` regex compilation - document why they're safe or use explicit error handling
- Ensure HTTP client creation failure is handled gracefully at startup

## Capabilities

### New Capabilities

None - this is a robustness improvement to existing code, not a new feature.

### Modified Capabilities

None - this change improves implementation resilience without changing any specification-level behavior.

## Impact

**Files to modify:**
- `src/main.rs` - 4 `expect()` calls:
  - Line 60: `expect("Failed to create log file")` - startup, low risk
  - Line 150: `expect("Failed to create tokio runtime")` - startup, low risk  
  - Line 895: `expect("Could not get default display")` - startup, low risk
  - Line 1230: `expect("bg_turn should never be negative")` - **HOT PATH, CRITICAL**
- `src/services/log_parser.rs` - 11 calls:
  - Line 245: `expect("current_entity was Some")` - invariant in entity parsing, medium risk
  - Lines 108-170: 10 `unwrap()` on `Regex::new()` - compile-time constants, low risk but should document
- `src/services/api/client.rs` - 1 call:
  - Line 86: `expect("Failed to create HTTP client")` - startup, TLS failure would be unrecoverable anyway

**Risk:** Low - changes are defensive, improving error handling without changing logic.

**Testing:** Existing 297 tests should continue to pass. No new tests needed for defensive code.
