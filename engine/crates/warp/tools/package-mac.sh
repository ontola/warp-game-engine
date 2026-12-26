#!/bin/sh
# Package a Luau game for macOS: "TITLE.app" with the warp executable and the
# game folder in Contents/Resources/game, zipped for the store. Started
# without arguments it runs that game; the package's entrypoint is
# "TITLE.app/Contents/MacOS/TITLE". Prints that entrypoint.
#   engine/crates/warp/tools/package-mac.sh games/neon-siege target/release/warp build/neon-siege-mac.zip
#
# Signed ad hoc, which is enough for a Splitscreen Club host: its downloads
# carry no quarantine flag. A copy from a browser would need a Developer ID.
set -eu
[ $# -eq 3 ] || { echo "usage: $0 GAME EXECUTABLE OUT.zip" >&2; exit 2; }
game=$1
executable=$2
archive=$3
here=$(cd "$(dirname "$0")" && pwd)
[ -f "$game/main.luau" ] || { echo "$game has no main.luau" >&2; exit 1; }
[ -e "$archive" ] && { echo "$archive exists already" >&2; exit 1; }
field() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$game/gamenight.json" "$1"; }
title=$(field title)
id=$(field id)
version=$(git -C "$here" log -1 --format=%cd --date=format:%Y.%-m.%-d 2>/dev/null || echo 0.0.0)

stage=$(mktemp -d)
app="$stage/$title.app"
resources="$app/Contents/Resources"
binary="$app/Contents/MacOS/$title"
mkdir -p "$app/Contents/MacOS" "$resources"
cp "$executable" "$binary"
chmod 755 "$binary"
cp -R "$game" "$resources/game"
# Headless playtests stay in the repository; the package is what players run.
packaged="$resources/game"
if [ -f "$packaged/scripts/recordings.toml" ]; then
    python3 "$here/../../../tools/recordings.py" "$game" --dest "$packaged"
fi
rm -rf "$packaged/scripts"
# Recordings a samples.lock lists travel inside the package.
if [ -f "$packaged/samples.lock" ]; then "$binary" samples "$packaged" --bundle >&2; fi

icon="$game/assets/gamenight/icon.png"
icon_key=
if [ -f "$icon" ]; then
    iconset="$stage/AppIcon.iconset"
    mkdir "$iconset"
    for size in 16 32 128 256 512; do
        sips -z $size $size "$icon" --out "$iconset/icon_${size}x${size}.png" >/dev/null
    done
    iconutil -c icns "$iconset" -o "$resources/AppIcon.icns"
    icon_key='<key>CFBundleIconFile</key><string>AppIcon</string>'
fi
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>$title</string>
    <key>CFBundleDisplayName</key><string>$title</string>
    <key>CFBundleIdentifier</key><string>club.splitscreen.game.$id</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleExecutable</key><string>$title</string>
    $icon_key
    <key>LSMinimumSystemVersion</key><string>12.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.games</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
plutil -lint "$app/Contents/Info.plist" >&2
xattr -cr "$app"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
mkdir -p "$(dirname "$archive")"
archive=$(cd "$(dirname "$archive")" && pwd)/$(basename "$archive")
# zip keeps the executable bit, which the host's installer restores.
(cd "$stage" && zip -qrX "$archive" "$title.app")
rm -rf "$stage"
echo "$title.app/Contents/MacOS/$title"
