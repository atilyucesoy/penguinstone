## ADDED Requirements

### Requirement: Detect hero selection phase
The system SHALL detect when the player enters the hero selection (mulligan) phase in Battlegrounds.

#### Scenario: Hero selection phase starts
- **WHEN** the log indicates STEP=BEGIN_MULLIGAN
- **AND** the game is identified as Battlegrounds
- **THEN** the system emits a HeroSelectionStarted event

#### Scenario: Hero selection during non-BG game
- **WHEN** STEP=BEGIN_MULLIGAN is detected
- **AND** the game is NOT Battlegrounds
- **THEN** no HeroSelectionStarted event is emitted

### Requirement: Extract offered hero entities
The system SHALL identify the hero entities offered to the player during selection.

#### Scenario: Detect four hero choices (standard)
- **WHEN** FULL_ENTITY events create entities with CARDTYPE=HERO
- **AND** the entities are in the SETASIDE zone
- **AND** exactly 4 such entities are created during mulligan
- **THEN** the system captures all 4 hero entity IDs and card IDs

#### Scenario: Detect two hero choices (after reroll)
- **WHEN** heroes are rerolled during selection
- **AND** 2 new hero entities appear
- **THEN** the system updates to track the new 2 hero choices

#### Scenario: Filter non-hero entities
- **WHEN** FULL_ENTITY events create non-hero entities during mulligan
- **THEN** those entities are not included in the hero choices

### Requirement: Map CardID to DBF ID
The system SHALL map hero CardID strings to numeric DBF IDs for API requests.

#### Scenario: Known hero CardID
- **WHEN** a hero entity has CardID like "BG_HERO_xxx"
- **THEN** the system resolves the corresponding DBF ID from the card database

#### Scenario: Unknown hero CardID
- **WHEN** a hero entity has an unrecognized CardID
- **THEN** the system logs a warning and excludes that hero from API requests

### Requirement: Detect hero selection completion
The system SHALL detect when the player completes hero selection.

#### Scenario: Player picks a hero
- **WHEN** one of the offered hero entities transitions to ZONE=PLAY
- **OR** STEP changes from BEGIN_MULLIGAN to MAIN_READY
- **THEN** the system emits a HeroSelectionComplete event with the chosen hero

#### Scenario: Hero selection timeout
- **WHEN** the game auto-selects a hero due to timeout
- **THEN** the system still detects the selection completion and chosen hero

### Requirement: Emit hero choices event
The system SHALL emit an event containing all hero choices for API consumption.

#### Scenario: Heroes detected successfully
- **WHEN** hero entities are extracted
- **AND** DBF IDs are resolved
- **THEN** the system emits HeroChoicesAvailable(Vec<HeroChoice>) with entity_id, card_id, and dbf_id

#### Scenario: Partial DBF resolution
- **WHEN** some but not all hero DBF IDs can be resolved
- **THEN** the system emits the event with available heroes and logs warnings for missing ones

### Requirement: Detect hero reroll
The system SHALL detect when the player uses the reroll option during hero selection.

#### Scenario: Reroll detected
- **WHEN** the original hero entities are replaced with new ones
- **AND** fewer heroes (typically 2) are offered
- **THEN** the system emits HeroRerolled event and updates choices with is_reroll=true
