## ADDED Requirements

### Requirement: GTK4 Application Initialization
The system SHALL initialize a GTK4 application using GtkApplication with a unique application ID "com.battlegrounds.tracker".

#### Scenario: Application starts successfully
- **WHEN** the application binary is executed
- **THEN** a GTK4 application instance is created and the main loop starts

#### Scenario: Single instance enforcement
- **WHEN** a second instance of the application is launched
- **THEN** the existing instance is activated instead of starting a new one

### Requirement: Glib Main Context Integration
The system SHALL run the glib main context on the main thread to handle GTK4 events.

#### Scenario: GTK events are processed
- **WHEN** the application is running
- **THEN** all GTK4 widget events are processed on the glib main loop

### Requirement: Tokio Runtime Coexistence
The system SHALL spawn a tokio runtime on a background thread for log watching while GTK4 runs on the main thread.

#### Scenario: Log watcher runs alongside UI
- **WHEN** the application starts
- **THEN** the tokio runtime is spawned and log watching begins in parallel with the GTK4 main loop

#### Scenario: Clean shutdown
- **WHEN** the GTK4 application receives a quit signal
- **THEN** the tokio runtime is gracefully shut down and all resources are released

### Requirement: Application Lifecycle Hooks
The system SHALL provide lifecycle hooks for startup, activate, and shutdown phases.

#### Scenario: Startup hook initializes resources
- **WHEN** the GtkApplication emits the startup signal
- **THEN** shared resources (log watcher, viewmodel) are initialized

#### Scenario: Activate hook shows UI
- **WHEN** the GtkApplication emits the activate signal
 **THEN** the overlay window is created and shown

#### Scenario: Shutdown hook cleans up
- **WHEN** the GtkApplication emits the shutdown signal
- **THEN** all background tasks are cancelled and resources are freed
