## ADDED Requirements

### Requirement: HTTP client with retry logic
The system SHALL provide an HTTP client wrapper that automatically retries failed requests with exponential backoff.

#### Scenario: Successful request on first attempt
- **WHEN** the API request succeeds on the first attempt
- **THEN** the response is returned immediately without retry

#### Scenario: Request succeeds after transient failure
- **WHEN** the first request fails with a 5xx error or network timeout
- **AND** a subsequent retry succeeds
- **THEN** the successful response is returned

#### Scenario: Request fails after max retries
- **WHEN** all retry attempts fail
- **THEN** the system returns an error with the last failure reason

### Requirement: OAuth token management
The system SHALL load, store, and refresh OAuth tokens for HSReplay authentication.

#### Scenario: Load existing valid token
- **WHEN** a valid OAuth token exists in the data directory
- **AND** the token has not expired
- **THEN** the system uses the existing token for API requests

#### Scenario: Refresh expired token
- **WHEN** an OAuth token exists but has expired
- **AND** a refresh token is available
- **THEN** the system automatically refreshes the token before making API requests

#### Scenario: No token available
- **WHEN** no OAuth token exists and no trial token is available
- **THEN** the system falls back to public endpoints only

### Requirement: Trial token support
The system SHALL support Tier7 trial tokens for users without Premium subscriptions.

#### Scenario: Activate trial token
- **WHEN** no OAuth token is available
- **AND** the user has remaining trial uses
- **THEN** the system activates a trial token for the current game session

#### Scenario: Reuse trial token within game
- **WHEN** a trial token was activated for the current game
- **AND** another API request is made for the same game
- **THEN** the system reuses the existing trial token

#### Scenario: Trial tokens exhausted
- **WHEN** no OAuth token is available
- **AND** the user has no remaining trial uses
- **THEN** the system falls back to public endpoints and notifies the user

### Requirement: Hero pick stats API
The system SHALL fetch hero pick statistics from the Tier7 API.

#### Scenario: Fetch stats with valid authentication
- **WHEN** hero DBF IDs are provided
- **AND** valid authentication (OAuth or trial token) is available
- **THEN** the system returns hero stats including tier, average placement, and pick rate

#### Scenario: Fetch stats without premium access
- **WHEN** hero DBF IDs are provided
- **AND** no premium authentication is available
- **THEN** the system fetches basic hero guides from the public endpoint

### Requirement: Response caching
The system SHALL cache API responses to avoid redundant requests.

#### Scenario: Return cached response
- **WHEN** the same API request is made within the cache TTL (5 seconds)
- **THEN** the cached response is returned without making a network request

#### Scenario: Refresh cache after TTL
- **WHEN** the cache TTL has expired
- **THEN** the system makes a fresh API request and updates the cache

### Requirement: Request rate limiting
The system SHALL limit the rate of API requests to avoid overwhelming the server.

#### Scenario: Concurrent requests deduplicated
- **WHEN** multiple identical requests are initiated simultaneously
- **THEN** only one network request is made and the result is shared

#### Scenario: Sequential requests respected
- **WHEN** requests are made in sequence faster than the minimum interval
- **THEN** the system delays subsequent requests to maintain the rate limit
