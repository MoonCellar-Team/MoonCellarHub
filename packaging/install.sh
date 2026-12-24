#!/usr/bin/env bash
# Installs a release build of MoonCellarHub for the current user.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
bin_dir="$HOME/.local/bin"
apps_dir="$data_dir/applications"
icons_dir="$data_dir/icons/hicolor/256x256/apps"
hub_dir="${MOONCELLARHUB_DATA_DIR:-$data_dir/MoonCellarHub}"

echo "building release binary"
(cd "$root" && cargo build --release)

mkdir -p "$bin_dir" "$apps_dir" "$icons_dir" "$hub_dir"
install -m 755 "$root/target/release/mooncellarhub-gui" "$bin_dir/mooncellarhub-gui"
install -m 644 "$root/assets/app-icon.png" "$icons_dir/mooncellarhub.png"

# MoonCellarHub itself rewrites this entry on start-up; writing it here makes the app
# appear in the menu before the first launch.
cat > "$apps_dir/MoonCellarHub.desktop" <<EOF
[Desktop Entry]
Name=MoonCellarHub
Comment=MoonCellarHub Game Launcher
Exec="$bin_dir/mooncellarhub-gui"
Icon=$icons_dir/mooncellarhub.png
Terminal=false
Type=Application
Categories=MoonCellarHub;Games;
EOF

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$apps_dir" || true
fi

echo "installed: $bin_dir/mooncellarhub-gui"
echo "data:      $hub_dir"
