## 1. Extend ApiClient

- [x] 1.1 Add `post_with_headers` method to `ApiClient` in `src/services/api/client.rs`
- [x] 1.2 Modify `post_with_retry` to accept optional headers parameter
- [x] 1.3 Add unit tests for `post_with_headers` retry behavior

## 2. Refactor HSReplayClient

- [x] 2.1 Update `get_hero_pick_stats` to use `post_with_headers` instead of raw `inner().post()`
- [x] 2.2 Verify existing tests pass after refactor

## 3. Documentation

- [x] 3.1 Update tech-debt.md to mark API retry logic as completed
