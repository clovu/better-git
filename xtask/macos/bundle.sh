#!/bin/bash
# Invoked from the workspace root by cargo xtask bundle-mac.
set -euo pipefail
binary=$1
version=$2
app_resources=crates/app/resources
out="$(dirname "$binary")/bundle"
mkdir -p "$out"
stage=$(mktemp -d "$out/.build.XXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/volume/Better Git.app"
resources="$app/Contents/Resources"
icons="$stage/AppIcon.iconset"
mkdir -p "$app/Contents/MacOS" "$resources" "$icons"
install -m 755 "$binary" "$app/Contents/MacOS/better-git"
cp -X LICENSE "$resources/"
sed "s/@VERSION@/${version%%[-+]*}/g" "$app_resources/macos/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"

for size in 16 32 128 256 512; do
    for scale in 1 2; do
        pixels=$((size * scale))
        suffix=''
        if [[ $scale == 2 ]]; then suffix='@2x'; fi
        sips -s format png -z "$pixels" "$pixels" "$app_resources/app-icon.png" \
            --out "$icons/icon_${size}x$size$suffix.png" >/dev/null
    done
done
iconutil -c icns "$icons" -o "$resources/AppIcon.icns"
codesign --force --sign - "$app"
codesign --verify --strict --verbose "$app"

if [[ ${3:-} != --app-only ]]; then
    arch=$(lipo -archs "$binary")
    dmg="Better-Git-$version-$arch.dmg"
    ln -s /Applications "$stage/volume/Applications"
    hdiutil create -quiet -volname 'Better Git' -srcfolder "$stage/volume" \
        -fs HFS+ -format UDZO "$stage/$dmg"
    hdiutil verify -quiet "$stage/$dmg"
    mv -f "$stage/$dmg" "$out/$dmg"
    echo "Created $out/$dmg"
fi

# Keep the previous build until the replacement has passed verification.
if [[ -e "$out/Better Git.app" ]]; then
    mv "$out/Better Git.app" "$stage/previous.app"
fi
mv "$app" "$out/Better Git.app"
echo "Created $out/Better Git.app"
