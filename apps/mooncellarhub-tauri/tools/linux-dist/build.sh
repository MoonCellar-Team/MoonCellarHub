#!/usr/bin/env bash
set -euo pipefail

APP_DIR="$(cd -- "$(dirname -- "$0")/../.." && pwd)"
REPO_ROOT="$(cd -- "$APP_DIR/../.." && pwd)"
IMAGE="${MOONCELLAR_TAURI_IMAGE:-localhost/mooncellar-tauri-build:latest}"

if ! podman image exists "$IMAGE"; then
  echo "error: podman image $IMAGE not found. Build it from MoonCellar packages/tauri-app-template first." >&2
  exit 1
fi

mkdir -p "${HOME}/.cache/mooncellar-tauri-cargo" "${HOME}/.cache/mooncellar-tauri-linuxdeploy"
echo "==> building MoonCellarHub (Tauri 2 AppImage with bundled webkit2gtk-4.1) inside $IMAGE"
podman run --rm \
  -e APPIMAGE_EXTRACT_AND_RUN=1 \
  -e NO_STRIP=true \
  -v "$REPO_ROOT:/work:Z" \
  -v "${HOME}/.cache/mooncellar-tauri-cargo:/usr/local/cargo/registry:Z" \
  -v "${HOME}/.cache/mooncellar-tauri-linuxdeploy:/root/.cache/tauri:Z" \
  -w /work/apps/mooncellarhub-tauri \
  "$IMAGE" \
  bash -euo pipefail -c '
    bun install
    bunx tauri build --bundles appimage
  '

mkdir -p "$REPO_ROOT/dist"
cp -f "$APP_DIR"/src-tauri/target/release/bundle/appimage/*.AppImage "$REPO_ROOT/dist/"
echo "==> built AppImage:"
ls -lh "$REPO_ROOT"/dist/*.AppImage
