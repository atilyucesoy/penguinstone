## Context

The `ApiClient` in `src/services/api/client.rs` already provides robust retry logic with exponential backoff for both GET and POST requests. However, the `get_hero_pick_stats()` method in `HSReplayClient` bypasses this infrastructure by calling `self.client.inner().post()` directly to add custom authentication headers (Bearer token for OAuth, X-Trial-Token for trial access).

This creates an inconsistency where the most important API call (hero tier stats during hero selection) has zero retry resilience, while less critical public endpoints benefit from full retry logic.

## Goals / Non-Goals

**Goals:**
- Extend `ApiClient` to support POST requests with custom headers while preserving retry logic
- Refactor `get_hero_pick_stats()` to use the new retry-capable method
- Maintain backward compatibility with existing API client usage

**Non-Goals:**
- Changing retry parameters (already 3 retries, 500ms base delay - suitable defaults)
- Adding caching for POST requests (POST requests should not be cached)
- Modifying authentication logic (token selection, trial activation, etc.)
- Adding metrics or observability (can be future work)

## Decisions

### Decision 1: Add `post_with_headers` method to ApiClient

**Choice:** Add a new method `post_with_headers<T, B>(url, body, headers)` that accepts a `reqwest::header::HeaderMap`.

**Rationale:**
- Minimal API surface change - just one new method
- Uses existing `post_with_retry` infrastructure internally
- Type-safe header handling via `HeaderMap`
- Doesn't require restructuring existing code

**Alternatives considered:**
- Builder pattern for requests - overkill for single use case, adds complexity
- Closure-based header injection - harder to test and document
- Subclassing/wrapping reqwest Request - fights the library's design

### Decision 2: Reuse existing retry infrastructure

**Choice:** The new method will call into a modified `post_with_retry` that accepts optional headers.

**Rationale:**
- DRY - no duplicate retry logic
- Same backoff parameters (500ms base, 2x multiplier, 3 max retries)
- Same error handling semantics

## Risks / Trade-offs

**[Risk]** Header cloning on each retry attempt
→ **Mitigation:** HeaderMap is cheap to clone (few headers, small strings). Acceptable for 3 max retries.

**[Risk]** API drift if retry parameters need to differ for authenticated requests
→ **Mitigation:** Current approach uses same parameters. Can add per-request config later if needed.

**[Trade-off]** Slightly more complex `post_with_retry` signature
→ **Accepted:** Internal method, not part of public API. Clarity over purity.
