#!/usr/bin/env bash
# Builds the MoonCellarHub Tauri 2 AppImage.
#
# Produces: dist/MoonCellarHub_<version>_amd64.AppImage
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

exec "$root/apps/mooncellarhub-tauri/tools/linux-dist/build.sh" "$@"
