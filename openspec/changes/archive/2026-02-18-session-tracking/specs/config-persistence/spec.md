## ADDED Requirements

### Requirement: Config file location
The system SHALL store configuration at `$XDG_CONFIG_HOME/battlegrounds-tracker/config.json`. If the directory does not exist, it SHALL be created.

#### Scenario: Default config location
- **WHEN** XDG_CONFIG_HOME is not set
- **THEN** config is stored at `~/.config/battlegrounds-tracker/config.json`

#### Scenario: Custom XDG_CONFIG_HOME
- **WHEN** XDG_CONFIG_HOME is `/custom/config`
- **THEN** config is stored at `/custom/config/battlegrounds-tracker/config.json`

### Requirement: Config structure
The Config struct SHALL contain: `show_session_panel: bool` (default: true), `auto_start_session: bool` (default: true).

#### Scenario: Default configuration
- **WHEN** no config file exists
- **THEN** Config is created with show_session_panel = true
- **THEN** Config is created with auto_start_session = true

### Requirement: Load configuration
The system SHALL provide a `Config::load()` method that reads from the config file. If the file doesn't exist or is invalid, it SHALL return default values.

#### Scenario: Loading existing config
- **WHEN** config.json contains `{"show_session_panel": false}`
- **THEN** Config.show_session_panel is false
- **THEN** Config.auto_start_session is true (default for missing field)

#### Scenario: Corrupted config file
- **WHEN** config.json contains invalid JSON
- **THEN** Config::load() returns default configuration
- **THEN** no error is propagated to the user

#### Scenario: Missing config file
- **WHEN** config.json does not exist
- **THEN** Config::load() returns default configuration

### Requirement: Save configuration
The system SHALL provide a `Config::save(&self)` method that writes the configuration to the config file in pretty-printed JSON format.

#### Scenario: Saving configuration
- **WHEN** Config::save() is called
- **THEN** config.json is written with pretty-printed JSON
- **THEN** the file contains all current config values

#### Scenario: Creating config directory
- **WHEN** Config::save() is called and directory doesn't exist
- **THEN** the directory is created
- **THEN** the config file is saved successfully

### Requirement: Config serde compatibility
The Config struct SHALL derive `Serialize` and `Deserialize` from serde, with `#[serde(default)]` on fields to handle missing keys gracefully.

#### Scenario: Forward compatibility
- **WHEN** config.json contains unknown fields
- **THEN** Config::load() ignores unknown fields
- **THEN** known fields are loaded correctly

#### Scenario: Backward compatibility
- **WHEN** a new config field is added to the struct
- **THEN** old config files without the field load with the default value
