#!/usr/bin/env bash
# Builds the MoonCellarHub AppImage (Tauri 2 by default; pass --egui for the legacy egui build).
#
# Produces: dist/MoonCellarHub_<version>_amd64.AppImage (Tauri 2)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

if [ "${1:-}" != "--egui" ]; then
    exec "$root/apps/mooncellarhub-tauri/tools/linux-dist/build.sh" "$@"
fi

# cargo is often installed in ~/.cargo/bin, which a non-login shell misses.
if ! command -v cargo >/dev/null 2>&1 && [ -x "$HOME/.cargo/bin/cargo" ]; then
    PATH="$HOME/.cargo/bin:$PATH"
fi

cd "$root"

version="$(awk -F'"' '/^version/ {print $2; exit}' Cargo.toml)"
build_dir="$root/target/appimage"
appdir="$build_dir/MoonCellarHub.AppDir"
cache_dir="$build_dir/.tools"
tool="$cache_dir/appimagetool-x86_64.AppImage"
out_dir="$root/dist"
out="$out_dir/MoonCellarHub-$version-x86_64.AppImage"

echo "==> building release binary"
cargo build --release --locked 2>/dev/null || cargo build --release

echo "==> assembling AppDir"
rm -rf "$appdir"
mkdir -p \
    "$appdir/usr/bin" \
    "$appdir/usr/share/applications" \
    "$appdir/usr/share/icons/hicolor/256x256/apps" \
    "$appdir/usr/share/metainfo"

install -m 755 "$root/target/release/mooncellarhub-gui" "$appdir/usr/bin/mooncellarhub-gui"

icon="$appdir/usr/share/icons/hicolor/256x256/apps/mooncellarhub.png"
if command -v pamscale >/dev/null 2>&1; then
    pngtopnm "$root/assets/app-icon.png" | pamscale -width 256 | pnmtopng > "$icon"
else
    install -m 644 "$root/assets/app-icon.png" "$icon"
fi
install -m 644 "$icon" "$appdir/mooncellarhub.png"

cat > "$appdir/mooncellarhub.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=MoonCellarHub
GenericName=Game launcher
Comment=MoonCellarHub Game Launcher
Exec=mooncellarhub-gui
Icon=mooncellarhub
Terminal=false
Categories=Game;Utility;
Keywords=MoonCellarHub;wine;proton;legendary;steam;launcher;
StartupWMClass=MoonCellarHub
EOF
install -m 644 "$appdir/mooncellarhub.desktop" "$appdir/usr/share/applications/mooncellarhub.desktop"

cat > "$appdir/usr/share/metainfo/mooncellarhub.appdata.xml" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>mooncellarhub</id>
  <name>MoonCellarHub</name>
  <summary>MoonCellarHub Game Launcher</summary>
  <metadata_license>CC0-1.0</metadata_license>
  <project_license>GPL-3.0-or-later</project_license>
  <description>
    <p>
      GUI for MoonCellarHub: game launchers built from wine, proton, legendary,
      RetroArch and native Linux executables, with generated shell scripts,
      desktop entries and Steam launch options.
    </p>
  </description>
  <launchable type="desktop-id">mooncellarhub.desktop</launchable>
  <content_rating type="oars-1.1"/>
</component>
EOF

cat > "$appdir/AppRun" <<'EOF'
#!/bin/sh
# Both the mounted AppImage and an extracted AppDir end up here.
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/mooncellarhub-gui" "$@"
EOF
chmod 755 "$appdir/AppRun"

if [ ! -x "$tool" ]; then
    echo "==> downloading appimagetool"
    mkdir -p "$cache_dir"
    curl -fsSL --retry 3 -o "$tool" \
        "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
    chmod +x "$tool"
fi

mkdir -p "$out_dir"
rm -f "$out"
echo "==> packing $out"
# FUSE is not guaranteed on every build host, so always extract and run.
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$tool" --no-appstream "$appdir" "$out"

echo
echo "built: $out"
ls -lh "$out" | awk '{print $5, $9}'
