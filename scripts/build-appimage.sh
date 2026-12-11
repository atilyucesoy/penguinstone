#!/usr/bin/env bash
# Build an AppImage for battlegrounds-tracker
# Usage: ./scripts/build-appimage.sh
#
# Prerequisites (build host only):
#   - Rust toolchain (cargo, rustc)
#   - GTK4 development libraries (libgtk-4-dev / gtk4-devel / gtk4)
#   - gtk4-layer-shell development library
#   - Cairo, GLib, XCB development libraries
#   - curl, file
#
# The resulting AppImage bundles all runtime dependencies so end users
# do not need any of the above packages installed.

set -euo pipefail

# --- Portability warning -----------------------------------------------------
#
# WARNING: This script builds the AppImage using libraries from the HOST system.
# If your distro compiles packages with -march=native (e.g., CachyOS, Gentoo),
# the bundled .so files will contain CPU-specific instructions (AVX-512, etc.)
# that cause SIGILL crashes on other machines.
#
# For distributable AppImages, use the container-based build instead:
#   ./scripts/build-appimage-container.sh
#
# This host-based script is suitable for local testing only.
# -----------------------------------------------------------------------------

if grep -q 'march=native' /etc/makepkg.conf 2>/dev/null || \
   grep -rq 'march=native' /etc/makepkg.conf.d/ 2>/dev/null; then
    echo ""
    echo "WARNING: Your system uses -march=native for package compilation."
    echo "The resulting AppImage will only work on CPUs with the same"
    echo "instruction set as this machine."
    echo ""
    echo "For a portable AppImage, use: ./scripts/build-appimage-container.sh"
    echo ""
    echo "Continuing in 5 seconds (Ctrl+C to abort)..."
    sleep 5
fi

# --- Configuration -----------------------------------------------------------

APP_NAME="penguinstone"
ARCH="x86_64"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
BUILD_DIR="${PROJECT_DIR}/build-appimage"
APPDIR="${BUILD_DIR}/${APP_NAME}.AppDir"
TOOLS_DIR="${BUILD_DIR}/tools"

LINUXDEPLOY="${TOOLS_DIR}/linuxdeploy-x86_64.AppImage"
LINUXDEPLOY_URL="https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage"

OUTPUT_FILE="${PROJECT_DIR}/PenguinStone-${ARCH}.AppImage"

# --- Functions ---------------------------------------------------------------

log() {
    echo "==> $*"
}

die() {
    echo "ERROR: $*" >&2
    exit 1
}

ensure_tool() {
    local name="$1" path="$2" url="$3"
    if [[ ! -f "${path}" ]]; then
        log "Downloading ${name}..."
        mkdir -p "${TOOLS_DIR}"
        curl -fSL -o "${path}" "${url}"
        chmod +x "${path}"
    fi
}

# --- Clean previous build ----------------------------------------------------

log "Cleaning previous build artifacts..."
rm -rf "${BUILD_DIR}"
rm -f "${OUTPUT_FILE}"
mkdir -p "${BUILD_DIR}" "${TOOLS_DIR}"

# --- Download tools ----------------------------------------------------------

log "Ensuring build tools are available..."
ensure_tool "linuxdeploy" "${LINUXDEPLOY}" "${LINUXDEPLOY_URL}"

# --- Build release binary ----------------------------------------------------

log "Building release binary (generic x86-64, runs on any 64-bit CPU)..."
RUSTFLAGS="${RUSTFLAGS:--C target-cpu=x86-64}" cargo build --release --manifest-path "${PROJECT_DIR}/Cargo.toml"

BINARY="${PROJECT_DIR}/target/release/${APP_NAME}"
[[ -f "${BINARY}" ]] || die "Release binary not found at ${BINARY}"

# --- Create AppDir structure -------------------------------------------------

log "Creating AppDir structure..."
mkdir -p "${APPDIR}/usr/bin"
mkdir -p "${APPDIR}/usr/share/applications"
mkdir -p "${APPDIR}/usr/share/icons/hicolor/scalable/apps"

# Copy binary
cp "${BINARY}" "${APPDIR}/usr/bin/${APP_NAME}"

# Copy desktop file
cp "${PROJECT_DIR}/assets/${APP_NAME}.desktop" "${APPDIR}/usr/share/applications/${APP_NAME}.desktop"

# Copy icon
cp "${PROJECT_DIR}/assets/${APP_NAME}.svg" "${APPDIR}/usr/share/icons/hicolor/scalable/apps/${APP_NAME}.svg"

# Also place icon and desktop at AppDir root (required by AppImage spec)
cp "${PROJECT_DIR}/assets/${APP_NAME}.svg" "${APPDIR}/${APP_NAME}.svg"
cp "${PROJECT_DIR}/assets/${APP_NAME}.desktop" "${APPDIR}/${APP_NAME}.desktop"

# --- Bundle the simulator sidecar (open ticket 06) ----------------------------
#
# Sidecar scripts + vendored node_modules + bundled card DB go to the stable
# in-AppImage location the runtime resolves via $APPDIR. Mirrors
# Containerfile.appimage. Node itself is NOT bundled: the user needs a system
# nodejs (>= 18) at runtime.

SIDECAR_APPDIR="${APPDIR}/usr/lib/battlegrounds-tracker/sidecar"
mkdir -p "${SIDECAR_APPDIR}"

cp "${PROJECT_DIR}/sidecar/server.mjs"\
   "${PROJECT_DIR}/sidecar/sim-worker.mjs"\
   "${PROJECT_DIR}/sidecar/package.json"\
   "${PROJECT_DIR}/sidecar/package-lock.json" "${SIDECAR_APPDIR}/"

log "Installing sidecar npm dependencies (npm ci)..."
(cd "${SIDECAR_APPDIR}" && npm ci --omit=dev)

CARDS_FILE="${SIDECAR_APPDIR}/firestone-cards.json"
CARDS_URL="https://static.zerotoheroes.com/data/cards/cards_enUS.gz.json"
if [[ -f "${XDG_CACHE_HOME:-${HOME}/.cache}/battlegrounds-tracker/firestone-cards.json" ]]; then
    cp "${XDG_CACHE_HOME:-${HOME}/.cache}/battlegrounds-tracker/firestone-cards.json" "${CARDS_FILE}"
elif [[ -f "${PROJECT_DIR}/sidecar/firestone-cards.json" ]]; then
    cp "${PROJECT_DIR}/sidecar/firestone-cards.json" "${CARDS_FILE}"
else
    log "Downloading bundled card DB (${CARDS_URL})..."
    curl -fSL -o "${CARDS_FILE}" "${CARDS_URL}"
fi
node -e 'JSON.parse(require("fs").readFileSync(process.argv[1], "utf8"))' "${CARDS_FILE}" \
    || die "bundled card DB is not valid JSON: ${CARDS_FILE}"

# --- Bundle shared libraries with linuxdeploy --------------------------------

# --- Bundled OCR (MMR on hover) ---
TESS_BIN="${TESSERACT_BIN:-/usr/bin/tesseract}"
TESS_DATA="${TESSDATA_DIR:-/usr/share/tesseract-ocr/5/tessdata}"
EXTRA_EXEC=()
if [[ -x "${TESS_BIN}" && -d "${TESS_DATA}" ]]; then
    log "Bundling tesseract (${TESS_BIN}) with eng/rus/pol/deu data..."
    cp "${TESS_BIN}" "${APPDIR}/usr/bin/tesseract"
    mkdir -p "${APPDIR}/usr/share/tessdata"
    [[ -d "${TESS_DATA}/configs" ]] && cp -r "${TESS_DATA}/configs" "${APPDIR}/usr/share/tessdata/"
    for l in eng rus pol deu osd; do
        [[ -f "${TESS_DATA}/${l}.traineddata" ]] && cp "${TESS_DATA}/${l}.traineddata" "${APPDIR}/usr/share/tessdata/"
    done
    EXTRA_EXEC=(--executable "${APPDIR}/usr/bin/tesseract")
else
    log "WARNING: tesseract not found; MMR will need a system tesseract"
fi

log "Bundling shared libraries..."

# Disable linuxdeploy's bundled strip -- it's too old for modern .relr.dyn sections
# and system libraries are already stripped by the distro package manager
export NO_STRIP=1

# Run linuxdeploy WITHOUT the GTK plugin (it has GTK4 compatibility issues).
# We handle GTK4 runtime assets manually below.
"${LINUXDEPLOY}" \
    --appdir "${APPDIR}" \
    --executable "${APPDIR}/usr/bin/${APP_NAME}" \
    "${EXTRA_EXEC[@]}" \
    --desktop-file "${APPDIR}/usr/share/applications/${APP_NAME}.desktop" \
    --icon-file "${APPDIR}/usr/share/icons/hicolor/scalable/apps/${APP_NAME}.svg"

# --- License notices ----------------------------------------------------------
# Our own license and third-party notices, plus the distro copyright file of
# every bundled shared library (and tesseract), found through dpkg.
log "Adding license notices..."
mkdir -p "${APPDIR}/usr/share/doc/bg-tracker"
cp "${PROJECT_DIR}/LICENSE" "${PROJECT_DIR}/THIRD_PARTY_NOTICES.md" "${APPDIR}/usr/share/doc/bg-tracker/" 2>/dev/null || true
if command -v dpkg >/dev/null 2>&1; then
    for f in "${APPDIR}"/usr/lib/*.so* "${APPDIR}/usr/bin/tesseract"; do
        [[ -e "$f" ]] || continue
        name=$(basename "$f")
        if [[ "$name" == "tesseract" ]]; then sys="${TESS_BIN}"; else sys=$(ldconfig -p 2>/dev/null | awk -v n="$name" '$1==n {print $NF; exit}' || true); fi
        [[ -n "$sys" ]] || continue
        pkg=$(dpkg -S "$(readlink -f "$sys")" 2>/dev/null | head -1 | cut -d: -f1 || true)
        if [[ -z "$pkg" ]]; then pkg=$(dpkg -S "$sys" 2>/dev/null | head -1 | cut -d: -f1 || true); fi
        if [[ -n "$pkg" && -f "/usr/share/doc/${pkg}/copyright" ]]; then
            mkdir -p "${APPDIR}/usr/share/doc/${pkg}"
            cp "/usr/share/doc/${pkg}/copyright" "${APPDIR}/usr/share/doc/${pkg}/"
        fi
    done
fi
for d in "${APPDIR}"/usr/lib/battlegrounds-tracker/sidecar/node_modules/* "${APPDIR}"/usr/lib/battlegrounds-tracker/sidecar/node_modules/@*/*; do
    [[ -d "$d" ]] || continue
    for lic in "$d"/LICENSE*; do
        [[ -f "$lic" ]] || continue
        mkdir -p "${APPDIR}/usr/share/doc/bg-tracker/node_modules/$(basename "$d")"
        cp "$lic" "${APPDIR}/usr/share/doc/bg-tracker/node_modules/$(basename "$d")/"
    done
done

"${LINUXDEPLOY}" \
    --appdir "${APPDIR}" \
    --desktop-file "${APPDIR}/usr/share/applications/${APP_NAME}.desktop" \
    --icon-file "${APPDIR}/usr/share/icons/hicolor/scalable/apps/${APP_NAME}.svg" \
    --output appimage

# --- Move output to project root ---------------------------------------------

# linuxdeploy outputs to current directory; move to project root if needed
if [[ -f "${OUTPUT_FILE}" ]]; then
    log "AppImage already at expected location."
else
    GENERATED=$(find . -maxdepth 1 \( -name "PenguinStone*.AppImage" -o -name "penguinstone*AppImage" -o -name "*.AppImage" \) -newer "${BINARY}" 2>/dev/null | head -1)
    if [[ -n "${GENERATED}" && -f "${GENERATED}" ]]; then
        mv "${GENERATED}" "${OUTPUT_FILE}"
    else
        die "Could not find generated AppImage file"
    fi
fi

# --- Verify ------------------------------------------------------------------

log "Verifying AppImage..."
[[ -f "${OUTPUT_FILE}" ]] || die "AppImage not found at ${OUTPUT_FILE}"

SIZE=$(du -h "${OUTPUT_FILE}" | cut -f1)
log "AppImage created successfully!"
log "  File: ${OUTPUT_FILE}"
log "  Size: ${SIZE}"
log ""
log "To run:"
log "  chmod +x $(basename "${OUTPUT_FILE}")"
log "  ./$(basename "${OUTPUT_FILE}")"

# --- Verify bundled libraries ------------------------------------------------

log ""
log "Checking for critical bundled libraries..."

CHECK_LIBS=(
    "libgtk-4"
    "libgtk4-layer-shell"
    "libcairo"
    "libglib-2.0"
    "libxcb-render"
)

APPDIR_LIB="${APPDIR}/usr/lib"
MISSING=0
for lib in "${CHECK_LIBS[@]}"; do
    if find "${APPDIR_LIB}" -name "${lib}*" 2>/dev/null | grep -q .; then
        log "  OK ${lib} bundled"
    else
        log "  MISS ${lib} NOT found in bundle"
        MISSING=1
    fi
done

if [[ ${MISSING} -eq 1 ]]; then
    log ""
    log "WARNING: Some libraries may not have been bundled."
    log "The AppImage might still work if the target system has these libraries."
    log "Test on a clean system to verify."
fi

log ""
log "Done!"
