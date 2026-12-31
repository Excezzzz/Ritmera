#!/bin/sh
set -eu
cd "$(dirname "$0")/../apps/desktop"
export MACOSX_DEPLOYMENT_TARGET=13.0
cargo build --release --locked
version=$(awk -F '"' '/^version = /{print $2; exit}' Cargo.toml)
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/disk"
app="$stage/disk/Ritmera.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$stage/Ritmera.iconset"
install -m 755 "${CARGO_TARGET_DIR:-target}/release/ritmera" "$app/Contents/MacOS/ritmera"
cp ../../LICENSE "$app/Contents/Resources/LICENSE"
qlmanage -t -s 1024 -o "$stage" assets/dev.maltronic.ritmera.svg >/dev/null
for side in 16 32 128 256 512; do
    for scale in 1 2; do
        suffix=""
        if [ "$scale" = 2 ]; then suffix="@2x"; fi
        size=$((side * scale))
        sips -z "$size" "$size" "$stage/dev.maltronic.ritmera.svg.png" \
            --out "$stage/Ritmera.iconset/icon_${side}x${side}${suffix}.png" >/dev/null
    done
done
iconutil -c icns "$stage/Ritmera.iconset" -o "$app/Contents/Resources/Ritmera.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Ritmera</string>
<key>CFBundleIdentifier</key><string>dev.maltronic.ritmera</string>
<key>CFBundleExecutable</key><string>ritmera</string>
<key>CFBundleIconFile</key><string>Ritmera</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ln -s /Applications "$stage/disk/Applications"
image="${CARGO_TARGET_DIR:-target}/Ritmera-$version-macOS-$(uname -m).dmg"
hdiutil create -ov -volname Ritmera -srcfolder "$stage/disk" -format UDZO "$image"
hdiutil verify "$image"
