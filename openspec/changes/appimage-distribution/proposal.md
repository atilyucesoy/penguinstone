## Why

The battlegrounds-tracker binary dynamically links against GTK4, gtk4-layer-shell, Cairo, GLib, X11/XCB, and other native libraries. This means other Linux users cannot simply download and run a binary -- they'd need to compile from source with a full Rust toolchain and all development headers installed. An AppImage bundles the application and its shared libraries into a single portable file that runs on most Linux distributions without installation.

## What Changes

- Add a `scripts/build-appimage.sh` script that automates the full AppImage build process:
  - Compiles a release binary (`cargo build --release`)
  - Creates the AppDir structure with the binary, `.desktop` file, and icon
  - Discovers and bundles required shared libraries (GTK4, layer-shell, Cairo, GLib, XCB, etc.)
  - Bundles GTK4 runtime assets (schemas, icons, loaders, theme modules)
  - Creates an `AppRun` entry point that sets `LD_LIBRARY_PATH`, `GDK_PIXBUF_MODULE_FILE`, `GTK_PATH`, etc.
  - Packages everything into a portable `.AppImage` file using `appimagetool`
- Add a `.desktop` file for desktop integration metadata
- Add an application icon (SVG)
- Document the build process and end-user usage

## Capabilities

### New Capabilities
- `appimage-packaging`: Build script, AppDir layout, library bundling, AppRun launcher, and appimagetool integration for producing a distributable AppImage

### Modified Capabilities
_None -- this is purely additive build/distribution tooling with no changes to application behavior or requirements._

## Impact

- **New files:** `scripts/build-appimage.sh`, `assets/battlegrounds-tracker.desktop`, `assets/battlegrounds-tracker.svg`, documentation
- **Dependencies:** Build-time dependency on `appimagetool` (downloaded by script if not present)
- **No code changes:** The Rust source code and Cargo.toml are unchanged
- **Binary size:** AppImage will be ~50-100MB due to bundled GTK4 libraries
- **Compatibility:** Targets x86_64 Linux with glibc (covers Ubuntu 22.04+, Fedora 38+, Arch, etc.)
