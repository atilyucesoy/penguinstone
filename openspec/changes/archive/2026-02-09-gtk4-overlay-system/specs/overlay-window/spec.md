## ADDED Requirements

### Requirement: Transparent Overlay Window
The system SHALL create a transparent window that allows the game to be visible behind it.

#### Scenario: Window has transparent background
- **WHEN** the overlay window is displayed
- **THEN** areas without UI elements show the underlying game window

#### Scenario: Window spans screen area
- **WHEN** the overlay window is created
- **THEN** it covers the full screen to allow panel placement anywhere

### Requirement: Click-Through Behavior
The system SHALL allow mouse input to pass through the overlay to the game underneath.

#### Scenario: Game receives mouse clicks
- **WHEN** the user clicks on an area of the overlay without UI panels
- **THEN** the click is received by the game window underneath

#### Scenario: Panels capture their own input
- **WHEN** the user clicks directly on a UI panel
- **THEN** the panel receives the click event (for future interactive panels)

### Requirement: Wayland Layer Shell Support
The system SHALL use gtk4-layer-shell on Wayland compositors for proper overlay behavior.

#### Scenario: Layer shell is used on Wayland
- **WHEN** the application runs on a Wayland session
- **THEN** gtk4-layer-shell is used to create the overlay on the overlay layer

#### Scenario: Overlay stays above game
- **WHEN** the game is running fullscreen on Wayland
- **THEN** the overlay remains visible above the game window

#### Scenario: No keyboard focus
- **WHEN** the overlay is displayed on Wayland
- **THEN** keyboard input continues to go to the game, not the overlay


### Requirement: Runtime Display Protocol Detection
The system SHALL detect the display protocol at runtime and choose the appropriate overlay method.

#### Scenario: Wayland detected
- **WHEN** WAYLAND_DISPLAY environment variable is set
- **THEN** the Wayland/layer-shell code path is used

#### Scenario: Detection logged
- **WHEN** the display protocol is detected
- **THEN** a log message indicates which protocol (Wayland) is being used
