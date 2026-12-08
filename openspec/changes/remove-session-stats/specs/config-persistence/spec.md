# Config Persistence - Delta Spec

Minor modification to remove session panel visibility config option.

## MODIFIED Requirements

### Requirement: Config structure
The Config struct SHALL contain: `auto_start_session: bool` (default: true).

Note: The `show_session_panel` field has been removed as the session panel feature no longer exists.

#### Scenario: Default configuration
- **WHEN** no config file exists
- **THEN** Config is created with auto_start_session = true

#### Scenario: Legacy config with show_session_panel
- **WHEN** config file contains `show_session_panel` field
- **THEN** the field is ignored (serde default behavior)
- **THEN** no error is raised
