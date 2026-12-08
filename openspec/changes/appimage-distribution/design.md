## Context

The battlegrounds-tracker is a GTK4 Wayland overlay application that dynamically links against ~20 shared libraries (GTK4 4.12+, gtk4-layer-shell, Cairo, GLib, XCB, etc.). Currently the only way to run it is to compile from source. We need a single-file distribution format that bundles all runtime dependencies so users can download and run without installing development headers or a Rust toolchain.

The application targets Wayland compositors with XWayland support (for Hearthstone window geometry detection). It uses gtk4-layer-shell for overlay positioning, which requires a Wayland session at runtime.

## Goals / Non-Goals

**Goals:**
- Produce a single `.AppImage` file (~50-100MB) that runs on x86_64 Linux with glibc
- Bundle all GTK4 runtime dependencies (libraries, schemas, icon theme, pixbuf loaders)
- Provide a build script that automates the entire packaging process
- Include proper `.desktop` file and icon for desktop integration
- Target compatibility with Ubuntu 22.04+, Fedora 38+, Arch Linux, and similar

**Non-Goals:**
- Cross-compilation (ARM, musl libc) -- x86_64 glibc only for now
- Flatpak, Snap, or DEB/RPM packaging -- those are separate future efforts
- Auto-update mechanism within the AppImage
- CI/CD pipeline for automated releases -- manual build for now
- Signing the AppImage with GPG

## Decisions

### 1. Use linuxdeploy + linuxdeploy-plugin-gtk for library bundling

**Decision:** Use `linuxdeploy` with its GTK plugin rather than manually tracing and copying shared libraries.

**Rationale:** `linuxdeploy` is the standard tool for creating AppImages from installed binaries. Its GTK plugin handles the complex task of bundling GTK4's runtime files (GSettings schemas, icon themes, pixbuf loaders, input method modules, media backends) which go far beyond just `.so` files. Manual library tracing with `ldd` would miss these runtime assets and produce a broken AppImage.

**Alternatives considered:**
- **Manual `ldd` + copy:** Too fragile -- misses GLib schemas, pixbuf loaders, GTK modules. Would require constant maintenance as dependencies change.
- **`appimagetool` directly:** Only packages an existing AppDir -- doesn't help with library discovery. Would still need manual bundling.
- **`pkg2appimage`:** YAML-recipe based, less flexible, and poorly maintained.

### 2. Build on the host system rather than in a Docker container

**Decision:** The build script runs directly on the host where the dev libraries are installed.

**Rationale:** The developer already has all build dependencies installed. Adding Docker complexity for a single-developer project is unnecessary overhead. The resulting AppImage is portable regardless of where it was built (libraries are bundled).

**Alternatives considered:**
- **Docker-based build:** More reproducible but adds significant complexity. Better suited for CI/CD later.
- **Build in a VM:** Even more overhead, no benefit for single-developer workflow.

### 3. AppRun wrapper sets environment variables for bundled libraries

**Decision:** The `linuxdeploy` GTK plugin generates an AppRun that sets `LD_LIBRARY_PATH`, `GDK_PIXBUF_MODULE_FILE`, `GSETTINGS_SCHEMA_DIR`, `GTK_PATH`, `GTK_IM_MODULE_DIR`, and related variables to point into the AppDir.

**Rationale:** GTK4 applications look for schemas, loaders, and modules via environment variables and compiled paths. Without these overrides, the bundled GTK would try to use the host's paths (which may not exist or may be incompatible versions).

### 4. Bundle gtk4-layer-shell inside the AppImage

**Decision:** Include `libgtk4-layer-shell.so` in the AppImage bundle.

**Rationale:** This is a less common library that many users won't have installed. It's critical for the overlay functionality. The `linuxdeploy` automatic dependency resolution should pick it up since the binary links against it.

### 5. SVG icon with rasterized fallback

**Decision:** Ship an SVG icon in `assets/` and let `linuxdeploy` handle icon installation in the AppDir.

**Rationale:** AppImage spec requires an icon. SVG scales to any size. `linuxdeploy` places it correctly in the AppDir icon hierarchy.

## Risks / Trade-offs

**[Risk] GTK4 version mismatch on target systems** → The AppImage bundles its own GTK4, so it's isolated from the host GTK version. However, the Wayland protocol version must be compatible. Targeting GTK 4.12 built on a reasonably recent system should work on most current distros.

**[Risk] gtk4-layer-shell requires Wayland compositor support** → This is a runtime requirement that the AppImage cannot solve. Users on X11-only sessions won't get overlay functionality. Document this as a known limitation.

**[Risk] Large file size (~50-100MB)** → Bundling GTK4 and all its dependencies is inherently large. This is acceptable for a desktop application and standard for GTK AppImages. No mitigation needed.

**[Risk] xcap/X11 screen capture libraries may have additional runtime dependencies** → The `xcap` crate uses X11 for screenshot capture. Its shared libraries should be picked up by `linuxdeploy`'s dependency scanner, but we need to verify at build time.

**[Risk] linuxdeploy GTK plugin may not fully support GTK4** → The plugin was originally designed for GTK3. GTK4 support has been added but may have edge cases. Mitigation: test the produced AppImage on a clean system and fix any missing assets manually if needed.

**[Trade-off] Build requires all dev libraries on host** → The build script assumes development headers are installed. This is acceptable since only the developer builds AppImages; end users just download the result.
