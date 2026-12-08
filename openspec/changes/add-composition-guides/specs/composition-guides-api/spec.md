## ADDED Requirements

### Requirement: Composition guide data structures
The system SHALL define data structures for storing composition guide information from the HSReplay API.

#### Scenario: Parse composition guide from API response
- **WHEN** the API returns a composition guide JSON object
- **THEN** the system parses it into a CompositionGuide struct containing id, name, tier, tier_rank, difficulty, primary_tribe, core_cards, addon_cards, how_to_play, when_to_commit, common_enablers, and summary fields

#### Scenario: Handle missing optional fields
- **WHEN** the API response is missing optional fields (e.g., previous_tier)
- **THEN** the system uses default values and continues parsing successfully

### Requirement: Fetch composition guides from HSReplay
The system SHALL fetch composition guide data from the HSReplay public API endpoint.

#### Scenario: Successful fetch of composition guides
- **WHEN** the application requests composition guides
- **AND** the HSReplay API is available
- **THEN** the system returns a list of CompositionGuide objects

#### Scenario: Handle API error gracefully
- **WHEN** the HSReplay API returns an error or is unreachable
- **THEN** the system logs the error and returns an empty list without crashing

#### Scenario: Cache composition guides in memory
- **WHEN** composition guides have been fetched successfully
- **AND** subsequent requests are made
- **THEN** the cached data is returned without additional network requests

### Requirement: Parse card references in guide text
The system SHALL parse card reference syntax in guide text fields.

#### Scenario: Extract card references from guide text
- **WHEN** guide text contains `[[Card Name||DBF_ID]]` patterns
- **THEN** the system extracts the card name and DBF ID for each reference

#### Scenario: Handle text without card references
- **WHEN** guide text contains no card references
- **THEN** the system returns the text unchanged

#### Scenario: Handle malformed card references
- **WHEN** guide text contains malformed card reference patterns
- **THEN** the system preserves the original text and logs a warning
