## MODIFIED Requirements

### Requirement: HTTP client with retry logic
The system SHALL provide an HTTP client wrapper that automatically retries failed requests with exponential backoff. The client SHALL support custom headers for authenticated POST requests while preserving retry logic.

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

#### Scenario: POST with custom headers retries on failure
- **WHEN** a POST request with custom headers fails with a network error
- **AND** a subsequent retry succeeds
- **THEN** the successful response is returned with headers preserved across retries

### Requirement: Hero pick stats API
The system SHALL fetch hero pick statistics from the Tier7 API with full retry support.

#### Scenario: Fetch stats with valid authentication
- **WHEN** hero DBF IDs are provided
- **AND** valid authentication (OAuth or trial token) is available
- **THEN** the system returns hero stats including tier, average placement, and pick rate

#### Scenario: Fetch stats without premium access
- **WHEN** hero DBF IDs are provided
- **AND** no premium authentication is available
- **THEN** the system fetches basic hero guides from the public endpoint

#### Scenario: Retry on transient network failure
- **WHEN** the Tier7 API request fails with a network error
- **AND** a retry succeeds
- **THEN** the hero stats are returned with correct authentication headers
