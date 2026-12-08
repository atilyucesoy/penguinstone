## 1. Assets and Metadata

- [x] 1.1 Create `assets/battlegrounds-tracker.desktop` with Name, Exec, Icon, Type, Categories
- [x] 1.2 Create `assets/battlegrounds-tracker.svg` application icon

## 2. Build Script

- [x] 2.1 Create `scripts/build-appimage.sh` with auto-download of linuxdeploy and GTK plugin
- [x] 2.2 Implement release binary compilation (`cargo build --release`)
- [x] 2.3 Create AppDir structure and copy binary, desktop file, and icon
- [x] 2.4 Run linuxdeploy with GTK plugin to bundle libraries and runtime assets
- [x] 2.5 Ensure script cleans previous build artifacts for idempotent builds
- [x] 2.6 Verify gtk4-layer-shell and X11/XCB libraries are included in bundle

## 3. Testing

- [x] 3.1 Build the AppImage on the development machine
- [ ] 3.2 Verify the AppImage launches and displays the overlay correctly
- [ ] 3.3 Verify the AppImage works on a system without GTK4 dev libraries installed

## 4. Documentation

- [x] 4.1 Document the AppImage build process in project docs
- [x] 4.2 Document end-user usage instructions (download, chmod +x, run)
