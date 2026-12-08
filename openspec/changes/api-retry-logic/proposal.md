## Why

The `get_hero_pick_stats()` method in `HSReplayClient` bypasses the `ApiClient` retry logic by using raw `self.client.inner().post()` to add custom authentication headers (Bearer token or X-Trial-Token). This means the most critical API call (hero tier stats) has no retry on network failures, making hero picking stats unreliable when the network is unstable or HSReplay has brief availability issues.

## What Changes

- Add a new `post_with_headers()` method to `ApiClient` that supports custom headers while preserving retry logic
- Refactor `get_hero_pick_stats()` to use the new method instead of bypassing `ApiClient`
- Ensure all Tier7 API calls benefit from exponential backoff retry (3 retries, 500ms base delay)

## Capabilities

### New Capabilities
- None - this is an internal implementation fix

### Modified Capabilities
- `hsreplay-api-client`: The API client's POST retry capability is extended to support custom headers, fixing the hero pick stats endpoint to properly retry on failures

## Impact

- **Code**: `src/services/api/client.rs` (add method), `src/services/api/hsreplay.rs` (refactor `get_hero_pick_stats`)
- **APIs**: No external API changes - internal improvement only
- **User experience**: Hero pick stats will be more reliable with automatic retry on transient failures
- **Dependencies**: None
