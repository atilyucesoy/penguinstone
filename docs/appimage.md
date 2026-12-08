# AppImage Distribution

## Overview

The battlegrounds-tracker can be packaged as an AppImage -- a single portable file that runs on most Linux distributions without installation.

The AppImage bundles:
- The release binary (compiled with LTO, generic x86-64 target)
- All shared libraries (GTK4, gtk4-layer-shell, Cairo, GLib, Pango, etc.)
- ~55 shared libraries and the combat-simulator sidecar bundle:
  `sidecar/` server + worker scripts, vendored `node_modules`
  (`@firestone-hs/simulate-bgs-battle` 1.1.724, pinned) and the bundled card
  database (`firestone-cards.json`, ~3.4 MB downloaded at build time) — so
  combat odds run **fully offline** at runtime (~25MB compressed total,
  container build)

## Building the AppImage

### Recommended: Container Build (portable)

The recommended way to build a distributable AppImage is using the container-based build script. This builds inside a Fedora 40 container where system libraries are compiled for generic x86-64, ensuring the AppImage runs on any x86-64 Linux machine.

**Prerequisites:** Docker or Podman

```bash
./scripts/build-appimage-container.sh
```

Output: `Battlegrounds_Tracker-x86_64.AppImage` (~25MB, includes the
sidecar + node_modules + card DB)

> **Why a container?** Distros like CachyOS and Gentoo compile system packages with `-march=native`, producing libraries with CPU-specific instructions (e.g., AVX-512 on Zen 5). Bundling those into an AppImage causes SIGILL crashes on machines without those CPU features. The container build avoids this entirely.

### Alternative: Host Build (local testing only)

For local testing on your own machine, you can build directly on the host:

**Prerequisites:**

**Arch Linux:**
```bash
sudo pacman -S gtk4 gtk4-layer-shell cairo glib2 libxcb xcb-util rust
```

**Ubuntu/Debian:**
```bash
sudo apt install libgtk-4-dev libgtk4-layer-shell-dev libcairo2-dev \
                 libglib2.0-dev libxcb1-dev curl file
```

```bash
./scripts/build-appimage.sh
```

> **Warning:** On distros with `-march=native` (CachyOS, Gentoo), the host build produces an AppImage that only works on CPUs with the same instruction set. Use the container build for distribution.

Output: `Battlegrounds_Tracker-x86_64.AppImage` (~44MB)

## Running the AppImage

### End User Instructions

```bash
# Download the AppImage
chmod +x Battlegrounds_Tracker-x86_64.AppImage
./Battlegrounds_Tracker-x86_64.AppImage
```

### Requirements (end user)

- **x86_64 Linux** with glibc (Ubuntu 22.04+, Fedora 38+, Arch, etc.)
- **Wayland compositor** with layer-shell support (KDE Plasma, GNOME, Sway, Hyprland)
- **XWayland** for Hearthstone window detection
- **FUSE** for mounting the AppImage (most distros include this by default)
- **System Node.js ≥ 18** — the combat odds simulator runs as a Node sidecar
  (top-level await + worker_threads need a modern runtime). The AppImage
  intentionally does NOT bundle node: install it with your package manager
  (`sudo pacman -S nodejs`, `sudo apt install nodejs`, ...). If node is not on
  `PATH`, point the tracker at it:

```bash
export BG_SIM_NODE_PATH=/usr/bin/node
./Battlegrounds_Tracker-x86_64.AppImage
```

Without Node.js the rest of the tracker works normally; only the combat
win-chances panel shows a setup-error message.

If FUSE is not available:
```bash
# Extract and run directly
./Battlegrounds_Tracker-x86_64.AppImage --appimage-extract
./squashfs-root/AppRun
```

## Simulator Sidecar (Runtime Behavior)

The combat odds engine runs as a persistent Node sidecar (started lazily on
the first combat, owned by `src/services/simulator.rs`), speaking JSON-lines
over stdio. At runtime it is fully offline: the card database was vendored
into the image at build time. Sidecar startup and readiness (including the
cards source — bundled card DB or developer cache) is logged via tracing.

Environment variables:

| Variable | Purpose | Default |
|----------|---------|---------|
| `BG_SIM_NODE_PATH` | Explicit node binary to spawn (checked before `PATH`) | Search `PATH` for `node` |
| `BG_SIM_SIDECAR_DIR` | Override the sidecar script directory (`server.mjs` + `node_modules/`) | `$APPDIR/usr/lib/battlegrounds-tracker/sidecar/` in an AppImage, `sidecar/` next to the crate manifest in dev builds |
| `BG_SIM_WORKERS` | Simulator worker-thread pool size (≥1) | `2` |

Resolution order for the sidecar dir: env override → AppDir layout → repo-relative fallback. See `SimulatorConfig::from_env()` in `src/services/simulator.rs`. Application options (e.g. `mid_combat_reruns`) live in the config file — see [configuration.md](configuration.md).

## Technical Notes

- The build script sets `NO_STRIP=1` because linuxdeploy's bundled `strip` is too old for modern `.relr.dyn` ELF sections. System libraries are already stripped by the distro package manager.
- The linuxdeploy GTK plugin is NOT used because it has GTK4 compatibility issues on some distros (expects a `gtk-4.0/modules/` directory that doesn't exist on Arch Linux). Libraries are bundled via linuxdeploy's standard dependency resolution instead.
- GTK4 runtime assets (GSettings schemas, pixbuf loaders, icon themes) are loaded from the host system. This means the target system needs basic GNOME/GTK runtime packages (not development packages).

## File Locations

When running (either as AppImage or native binary), the tracker uses these paths:

| What | Location |
|------|----------|
| Tracker logs | `~/bglnx-tracker/logs/tracker.log` |
| Config | `$XDG_CONFIG_HOME/battlegrounds-tracker/config.json` (default: `~/.config/battlegrounds-tracker/config.json`) |
| Screenshots | `$TMPDIR/battlegrounds-tracker/` (system temp directory) |
| Hearthstone Power.log | Auto-discovered (see below) or override with `HEARTHSTONE_LOG` |

All paths resolve via `$HOME` or XDG variables, so the AppImage works correctly regardless of launch directory.

## Hearthstone Log Discovery

The tracker automatically finds the Hearthstone `Power.log` file. Resolution order:

1. **`HEARTHSTONE_LOG` environment variable** -- if set, used directly (supports both a `Power.log` file path or a `Logs/` directory)
2. **Auto-discovery** -- scans all Bottles bottles and all Steam/Proton compatdata prefixes for Hearthstone log directories, picks the one with the newest session folder
3. **CLI argument** -- pass a path as the first argument: `./Battlegrounds_Tracker-x86_64.AppImage /path/to/Power.log`
4. **Fallback** -- `~/.local/share/Steam/steamapps/compatdata/477160/.../Logs`

### Scanned paths

**Bottles (Flatpak):** all directories under
`~/.var/app/com.usebottles.bottles/data/bottles/bottles/*/drive_c/Program Files (x86)/Hearthstone/Logs`

**Steam/Proton:** all directories under the Steam roots
`~/.local/share/Steam`, `~/.steam/root`, and `~/.steam/steam`, checking both
layouts:

- `steamapps/compatdata/*/pfx/drive_c/users/steamuser/AppData/Local/Blizzard/Hearthstone/Logs`
- `steamapps/compatdata/*/pfx/drive_c/Program Files (x86)/Hearthstone/Logs`

The second layout is used by Hearthstone installed through Battle.net.

### Automatic log.config creation

Hearthstone only writes `Power.log` if a `log.config` file exists in the Hearthstone install directory (sibling of the `Logs/` folder). On Windows, deck trackers like HDT create this file automatically. The tracker does the same on Linux -- if `log.config` is missing when the tracker starts, it creates one with the required `[Power]` section.

**Note:** Hearthstone must be restarted after `log.config` is created for logging to take effect. If the tracker was started before Hearthstone, this happens automatically. If Hearthstone was already running, restart it.

### Override example

```bash
# Point to a specific Steam prefix
export HEARTHSTONE_LOG="$HOME/.local/share/Steam/steamapps/compatdata/12345/pfx/drive_c/users/steamuser/AppData/Local/Blizzard/Hearthstone/Logs"
./Battlegrounds_Tracker-x86_64.AppImage

# Or point directly at a Power.log file
export HEARTHSTONE_LOG="/path/to/Power.log"
./Battlegrounds_Tracker-x86_64.AppImage
```

## Known Limitations

- The AppImage relies on a few host-provided libraries that linuxdeploy blacklists (glibc, libX11, libxcb, libwayland-client, EGL/GL). These are too ABI-sensitive to bundle safely.
- Not tested on musl-based distributions (Alpine, Void musl).
- ARM architectures are not supported (x86_64 only).
