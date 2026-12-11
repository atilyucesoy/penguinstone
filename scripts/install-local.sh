#!/usr/bin/env bash
# Install PenguinStone locally into ~/.local so it appears in the GNOME/KDE
# Applications menu with its icon and launches the PenguinStone Hub without a terminal.
#
# Usage:
#   ./scripts/install-local.sh            # builds --release and installs
#   ./scripts/install-local.sh --debug    # builds debug (faster) and installs
#   ./scripts/install-local.sh --no-build # installs already-built binary

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

PROFILE="release"
DO_BUILD=1
for arg in "$@"; do
    case "$arg" in
        --debug) PROFILE="debug" ;;
        --no-build) DO_BUILD=0 ;;
        -h|--help)
            echo "Usage: $0 [--debug] [--no-build]"
            exit 0
            ;;
        *)
            echo "Unknown option: $arg" >&2
            exit 1
            ;;
    esac
done

BIN_SRC="$REPO_ROOT/target/$PROFILE/penguinstone"
if [[ "$DO_BUILD" -eq 1 ]]; then
    echo "Building PenguinStone ($PROFILE)..."
    if [[ "$PROFILE" == "release" ]]; then
        cargo build --release --manifest-path "$REPO_ROOT/Cargo.toml" --bin penguinstone
    else
        cargo build --manifest-path "$REPO_ROOT/Cargo.toml" --bin penguinstone
    fi
elif [[ ! -x "$BIN_SRC" ]]; then
    # Fallback to debug binary if --no-build was passed and release isn't built yet
    if [[ -x "$REPO_ROOT/target/debug/penguinstone" ]]; then
        BIN_SRC="$REPO_ROOT/target/debug/penguinstone"
    else
        echo "Error: binary not found at $BIN_SRC (run without --no-build)" >&2
        exit 1
    fi
fi

BIN_DIR="$HOME/.local/bin"
APP_DIR="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/scalable/apps"

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"

echo "Installing binary -> $BIN_DIR/penguinstone"
install -m 0755 "$BIN_SRC" "$BIN_DIR/penguinstone"

echo "Installing icon   -> $ICON_DIR/penguinstone.svg"
install -m 0644 "$REPO_ROOT/assets/penguinstone.svg" "$ICON_DIR/penguinstone.svg"

DESKTOP_DST="$APP_DIR/io.github.penguinstone.desktop"
echo "Installing launcher -> $DESKTOP_DST"
cat > "$DESKTOP_DST" <<EOF
[Desktop Entry]
Name=PenguinStone
Comment=Unified Linux Hearthstone & Battlegrounds overlay tracker
Exec=$BIN_DIR/penguinstone
Icon=penguinstone
StartupWMClass=io.github.penguinstone
Type=Application
Categories=Game;Utility;
Terminal=false
EOF
chmod 0644 "$DESKTOP_DST"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" 2>/dev/null || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
fi

echo ""
echo "PenguinStone installed! Search for 'PenguinStone' in your Applications menu (or run $BIN_DIR/penguinstone)."
