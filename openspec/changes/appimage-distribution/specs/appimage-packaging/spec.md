## ADDED Requirements

### Requirement: Build script produces AppImage from release binary
The system SHALL provide a `scripts/build-appimage.sh` script that compiles the project in release mode and produces a self-contained `.AppImage` file in the project root.

#### Scenario: Successful AppImage build
- **WHEN** the developer runs `./scripts/build-appimage.sh` on a system with all build dependencies installed
- **THEN** the script compiles `cargo build --release`, creates an AppDir, bundles libraries, and outputs `Battlegrounds_Tracker-x86_64.AppImage` in the project root

#### Scenario: Missing build tools
- **WHEN** the developer runs the build script without `linuxdeploy` available
- **THEN** the script SHALL automatically download `linuxdeploy` and the GTK plugin to a local cache directory and use them for the build

### Requirement: AppImage bundles all GTK4 runtime dependencies
The AppImage SHALL include all shared libraries and runtime assets required by GTK4 so the application runs without any GTK4 packages installed on the target system.

#### Scenario: Run on system without GTK4 development libraries
- **WHEN** a user runs the AppImage on a Linux system that has glibc but no GTK4 dev packages
- **THEN** the application SHALL launch and display the overlay using its bundled GTK4 libraries

#### Scenario: Bundled GTK4 runtime assets
- **WHEN** the AppImage is built
- **THEN** it SHALL include GSettings schemas (compiled), pixbuf loaders, and the Adwaita icon theme subset required by GTK4

### Requirement: AppImage bundles gtk4-layer-shell
The AppImage SHALL include `libgtk4-layer-shell.so` so Wayland overlay functionality works without the library being installed on the host.

#### Scenario: Overlay on system without gtk4-layer-shell package
- **WHEN** a user runs the AppImage on a Wayland system without `libgtk4-layer-shell` installed
- **THEN** the overlay windows SHALL display correctly using the bundled layer-shell library

### Requirement: AppImage bundles X11/XCB libraries
The AppImage SHALL include the X11 and XCB shared libraries needed for XWayland window geometry detection and screenshot capture.

#### Scenario: Window detection with bundled X11 libraries
- **WHEN** the AppImage runs on a system with XWayland
- **THEN** Hearthstone window geometry detection SHALL work using the bundled X11/XCB libraries

### Requirement: AppRun sets correct environment for bundled libraries
The AppImage's entry point SHALL configure environment variables so that GTK4, GLib, and other bundled libraries find their runtime assets inside the AppDir.

#### Scenario: Environment variable configuration
- **WHEN** the AppImage is launched
- **THEN** `LD_LIBRARY_PATH`, `GDK_PIXBUF_MODULE_FILE`, `GSETTINGS_SCHEMA_DIR`, `GTK_PATH`, and related variables SHALL be set to point into the AppImage mount point

### Requirement: Desktop file and icon are included
The AppImage SHALL contain a `.desktop` file and an SVG icon for proper desktop integration and AppImage metadata.

#### Scenario: Desktop integration metadata
- **WHEN** the AppImage is inspected or integrated by a desktop environment
- **THEN** it SHALL provide a valid `.desktop` file with Name, Exec, Icon, Type, and Categories fields

#### Scenario: Application icon
- **WHEN** the AppImage is extracted or displayed in a file manager
- **THEN** an SVG icon SHALL be present representing the application

### Requirement: Build script is idempotent
The build script SHALL clean up previous build artifacts before creating a new AppImage, ensuring consistent output.

#### Scenario: Repeated builds
- **WHEN** the developer runs `build-appimage.sh` multiple times
- **THEN** each run SHALL produce a fresh AppImage without leftover artifacts from previous builds
