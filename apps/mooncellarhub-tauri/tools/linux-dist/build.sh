#!/usr/bin/env bash
set -euo pipefail

APP_DIR="$(cd -- "$(dirname -- "$0")/../.." && pwd)"
REPO_ROOT="$(cd -- "$APP_DIR/../.." && pwd)"
IMAGE="${MOONCELLAR_TAURI_IMAGE:-localhost/mooncellar-tauri-build:latest}"
PROFILE="${TAURI_PROFILE:-release}"
FAST_MODE=0
NO_BUNDLE=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --fast)
      FAST_MODE=1
      PROFILE="release-fast"
      shift
      ;;
    --no-bundle)
      NO_BUNDLE=1
      shift
      ;;
    --profile)
      PROFILE="${2:?missing value for --profile}"
      shift 2
      ;;
    -h|--help)
      cat <<'EOF'
Usage: build.sh [--fast] [--no-bundle] [--profile <name>]

  --fast             Use release-fast profile (no LTO, incremental) and fast
                     AppImage repack (cached AppDir + zstd level 3).
  --no-bundle        Build frontend and Rust binary only, skip AppImage bundling.
  --profile <name>   Cargo profile to build (default: release).
EOF
      exit 0
      ;;
    *)
      echo "error: unknown option: $1" >&2
      exit 2
      ;;
  esac
done

if ! podman image exists "$IMAGE"; then
  echo "error: podman image $IMAGE not found. Build it from MoonCellar packages/tauri-app-template first." >&2
  exit 1
fi

IMAGE_ID="$(podman image inspect --format '{{.Id}}' "$IMAGE")"

SELINUX_OPT=""
if command -v getenforce >/dev/null 2>&1 && [[ "$(getenforce 2>/dev/null || true)" != "Disabled" ]]; then
  SELINUX_OPT=":Z"
fi

CARGO_CACHE="${HOME}/.cache/mooncellar-tauri-cargo"
TARGET_CACHE="${HOME}/.cache/mooncellar-tauri-target"
LINUXDEPLOY_CACHE="${HOME}/.cache/mooncellar-tauri-linuxdeploy"
BUN_CACHE="${HOME}/.cache/mooncellar-tauri-bun"
mkdir -p "$CARGO_CACHE" "$TARGET_CACHE" "$LINUXDEPLOY_CACHE" "$BUN_CACHE"

PROFILE_DIR="$PROFILE"
if [[ "$PROFILE" == "dev" ]]; then
  PROFILE_DIR="debug"
fi

echo "==> building MoonCellarHub (profile=$PROFILE, fast=$FAST_MODE, no_bundle=$NO_BUNDLE) inside $IMAGE"
podman run --rm \
  -e APPIMAGE_EXTRACT_AND_RUN=1 \
  -e NO_STRIP=true \
  -e CARGO_TARGET_DIR=/cache/target \
  -e TAURI_BUILD_PROFILE="$PROFILE" \
  -e TAURI_BUILD_PROFILE_DIR="$PROFILE_DIR" \
  -e TAURI_FAST_MODE="$FAST_MODE" \
  -e TAURI_NO_BUNDLE="$NO_BUNDLE" \
  -e TAURI_IMAGE_ID="$IMAGE_ID" \
  -v "$REPO_ROOT:/work${SELINUX_OPT}" \
  -v "$CARGO_CACHE:/usr/local/cargo/registry${SELINUX_OPT}" \
  -v "$TARGET_CACHE:/cache/target${SELINUX_OPT}" \
  -v "$LINUXDEPLOY_CACHE:/root/.cache/tauri${SELINUX_OPT}" \
  -v "$BUN_CACHE:/root/.bun/install/cache${SELINUX_OPT}" \
  -w /work/apps/mooncellarhub-tauri \
  "$IMAGE" \
  bash -euo pipefail -c '
    if [[ ! -d node_modules || package.json -nt node_modules || ( -f bun.lock && bun.lock -nt node_modules ) ]]; then
      if [[ -f bun.lock ]]; then
        bun install --frozen-lockfile || bun install
      else
        bun install
      fi
      touch node_modules
    fi

    TAURI_PROFILE_ARGS=()
    if [[ "$TAURI_BUILD_PROFILE" == "dev" ]]; then
      TAURI_PROFILE_ARGS+=(--debug)
    elif [[ "$TAURI_BUILD_PROFILE" != "release" ]]; then
      TAURI_PROFILE_ARGS+=(-- --profile "$TAURI_BUILD_PROFILE")
    fi

    if [[ "$TAURI_NO_BUNDLE" == "1" ]]; then
      bunx tauri build --no-bundle "${TAURI_PROFILE_ARGS[@]}"
      exit 0
    fi

    BUNDLE_DIR="/cache/target/${TAURI_BUILD_PROFILE_DIR}/bundle/appimage"
    APPDIR="${BUNDLE_DIR}/MoonCellarHub.AppDir"
    STAMP_FILE="${APPDIR}/.fast-repack-stamp"
    CUR_STAMP="$(printf "%s\n" "$TAURI_IMAGE_ID"; sha256sum src-tauri/tauri.conf.json src-tauri/Cargo.lock src-tauri/icons/* 2>/dev/null | sort)"

    EXTRACTED="/root/.cache/tauri/appimagetool-extracted"
    PLUGIN_APPIMAGE="/root/.cache/tauri/linuxdeploy-plugin-appimage-x86_64/linuxdeploy-plugin-appimage.AppImage"
    if [[ "$TAURI_FAST_MODE" == "1" && ! -x "${EXTRACTED}/usr/bin/appimagetool" && -x "$PLUGIN_APPIMAGE" ]]; then
      rm -rf "$EXTRACTED"
      (cd /tmp && "$PLUGIN_APPIMAGE" --appimage-extract >/dev/null && mv /tmp/squashfs-root "$EXTRACTED")
    fi

    if [[ "$TAURI_FAST_MODE" == "1" && -x "${EXTRACTED}/usr/bin/appimagetool" && -x "${APPDIR}/usr/bin/mooncellarhub-tauri" && -f "$STAMP_FILE" && "$(cat "$STAMP_FILE")" == "$CUR_STAMP" ]]; then
      echo "==> fast repack: rebuilding binary and repacking cached AppDir (zstd level 3)"
      bunx tauri build --no-bundle "${TAURI_PROFILE_ARGS[@]}"
      install -m 755 "/cache/target/${TAURI_BUILD_PROFILE_DIR}/mooncellarhub-tauri" "${APPDIR}/usr/bin/mooncellarhub-tauri"

      RUNTIME_FILE="/root/.cache/tauri/runtime-x86_64"
      if [[ ! -s "$RUNTIME_FILE" ]]; then
        curl -fsSL --retry 3 -o "${RUNTIME_FILE}.tmp" \
          "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64" \
          && mv "${RUNTIME_FILE}.tmp" "$RUNTIME_FILE" || rm -f "${RUNTIME_FILE}.tmp"
      fi
      RUNTIME_ARGS=()
      if [[ -s "$RUNTIME_FILE" ]]; then
        RUNTIME_ARGS+=(--runtime-file "$RUNTIME_FILE")
      fi

      VERSION="$(sed -n '\''s/^[[:space:]]*"version":[[:space:]]*"\([^"]*\)".*/\1/p'\'' src-tauri/tauri.conf.json | head -n 1)"
      OUT_APPIMAGE="${BUNDLE_DIR}/MoonCellarHub_${VERSION}_amd64.AppImage"
      rm -f "${BUNDLE_DIR}"/*.AppImage
      PATH="${EXTRACTED}/usr/bin:${PATH}" ARCH=x86_64 appimagetool --no-appstream \
        "${RUNTIME_ARGS[@]}" \
        --mksquashfs-opt -Xcompression-level --mksquashfs-opt 3 \
        "$APPDIR" "$OUT_APPIMAGE"
    else
      bunx tauri build --bundles appimage "${TAURI_PROFILE_ARGS[@]}"
      if [[ -d "$APPDIR" ]]; then
        printf "%s" "$CUR_STAMP" > "$STAMP_FILE"
      fi
    fi
  '

if [[ "$NO_BUNDLE" == "0" ]]; then
  mkdir -p "$REPO_ROOT/dist"
  cp -f "$TARGET_CACHE/$PROFILE_DIR"/bundle/appimage/*.AppImage "$REPO_ROOT/dist/"
  echo "==> built AppImage:"
  ls -lh "$REPO_ROOT"/dist/*.AppImage
fi
