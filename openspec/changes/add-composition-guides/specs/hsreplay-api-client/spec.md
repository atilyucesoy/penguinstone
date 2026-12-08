## ADDED Requirements

### Requirement: Composition guides API endpoint
The system SHALL support fetching composition guides from the HSReplay public API.

#### Scenario: Fetch composition guides without authentication
- **WHEN** the application requests composition guides
- **THEN** the system makes a GET request to `/api/v1/battlegrounds/comp_guides/` without requiring authentication

#### Scenario: Return parsed composition guide list
- **WHEN** the API returns a successful response
- **THEN** the system parses and returns a list of CompositionGuide objects

#### Scenario: Handle rate limiting for composition guides
- **WHEN** composition guides are requested multiple times in rapid succession
- **THEN** the system deduplicates concurrent requests and respects rate limits
