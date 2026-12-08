#!/usr/bin/env bash
# Build a portable AppImage using a container (Docker/Podman)
#
# This builds inside a Fedora 40 container where system libraries are compiled
# for generic x86-64, ensuring the AppImage runs on any x86-64 Linux machine.
#
# Usage: ./scripts/build-appimage-container.sh
#
# Prerequisites:
#   - Docker or Podman
#
# Why a container?
#   CachyOS (and some other distros) compile system packages with -march=native,
#   producing libraries with CPU-specific instructions (AVX-512 on Zen 5, etc.).
#   Bundling those into an AppImage causes SIGILL crashes on other machines.
#   Building in a container with generic x86-64 libraries avoids this entirely.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
IMAGE_NAME="bt-appimage-builder"
OUTPUT_FILE="${PROJECT_DIR}/Battlegrounds_Tracker-x86_64.AppImage"

# --- Detect container runtime ------------------------------------------------

if command -v docker &>/dev/null; then
    RUNTIME="docker"
elif command -v podman &>/dev/null; then
    RUNTIME="podman"
else
    echo "ERROR: Neither docker nor podman found. Install one of them first." >&2
    exit 1
fi

echo "==> Using container runtime: ${RUNTIME}"

# --- Clean previous output ---------------------------------------------------

rm -f "${OUTPUT_FILE}"

# --- Build the container image -----------------------------------------------

echo "==> Building container image (this caches after first run)..."
${RUNTIME} build \
    -f "${PROJECT_DIR}/Containerfile.appimage" \
    -t "${IMAGE_NAME}" \
    "${PROJECT_DIR}"

# --- Extract the AppImage from the container ---------------------------------

echo "==> Extracting AppImage from container..."

# Create a temporary container, copy the file out, remove the container
CONTAINER_ID=$(${RUNTIME} create "${IMAGE_NAME}" /bin/true 2>/dev/null || true)

if [[ -z "${CONTAINER_ID}" ]]; then
    # If the multi-stage scratch image doesn't support create, use a build export
    echo "==> Using build export method..."
    ${RUNTIME} build \
        -f "${PROJECT_DIR}/Containerfile.appimage" \
        --target builder \
        -t "${IMAGE_NAME}-builder" \
        "${PROJECT_DIR}"

    CONTAINER_ID=$(${RUNTIME} create "${IMAGE_NAME}-builder" /bin/true)
    ${RUNTIME} cp "${CONTAINER_ID}:/Battlegrounds_Tracker-x86_64.AppImage" "${OUTPUT_FILE}"
    ${RUNTIME} rm "${CONTAINER_ID}" >/dev/null
else
    ${RUNTIME} cp "${CONTAINER_ID}:/Battlegrounds_Tracker-x86_64.AppImage" "${OUTPUT_FILE}"
    ${RUNTIME} rm "${CONTAINER_ID}" >/dev/null
fi

# --- Verify ------------------------------------------------------------------

if [[ ! -f "${OUTPUT_FILE}" ]]; then
    echo "ERROR: AppImage not found at ${OUTPUT_FILE}" >&2
    exit 1
fi

chmod +x "${OUTPUT_FILE}"

SIZE=$(du -h "${OUTPUT_FILE}" | cut -f1)
echo ""
echo "==> AppImage created successfully!"
echo "    File: ${OUTPUT_FILE}"
echo "    Size: ${SIZE}"
echo ""
echo "    This AppImage is built with generic x86-64 libraries"
echo "    and should run on any x86-64 Linux system."
echo ""
echo "    To run:"
echo "      ./$(basename "${OUTPUT_FILE}")"
