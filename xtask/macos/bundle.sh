#!/bin/bash
# Private entry point for bundle::macos, run from the workspace root.
set -euo pipefail

binary=$1
version=$2
app_resources=crates/app/resources
out="$(dirname "$binary")/bundle"
mkdir -p "$out"
stage=$(mktemp -d "$out/.build.XXXXXX")
trap 'rm -rf "$stage"' EXIT
volume="$stage/volume"
app="$volume/Better Git.app"

create_icon() {
    local icons="$stage/AppIcon.iconset"
    local size scale pixels suffix
    mkdir -p "$icons"
    for size in 16 32 128 256 512; do
        for scale in 1 2; do
            pixels=$((size * scale))
            suffix=''
            if [[ $scale == 2 ]]; then suffix='@2x'; fi
            sips -s format png -z "$pixels" "$pixels" "$app_resources/app-icon.png" \
                --out "$icons/icon_${size}x${size}$suffix.png" >/dev/null
        done
    done
    iconutil -c icns "$icons" -o "$1"
}

assemble_app() {
    local contents="$app/Contents"
    local resources="$contents/Resources"
    mkdir -p "$contents/MacOS" "$resources"
    install -m 755 "$binary" "$contents/MacOS/better-git"
    cp -X LICENSE "$resources/"
    # The plist uses the numeric version. The disk image keeps the full version.
    sed "s/@VERSION@/${version%%[-+]*}/g" "$app_resources/macos/Info.plist" > "$contents/Info.plist"
    plutil -lint "$contents/Info.plist"
    create_icon "$resources/AppIcon.icns"
}

sign_app() {
    codesign --force --sign - "$app"
    codesign --verify --strict --verbose "$app"
}

create_disk_image() {
    ln -s /Applications "$volume/Applications"
    hdiutil create -quiet -volname 'Better Git' -srcfolder "$volume" \
        -fs HFS+ -format UDZO "$1"
    hdiutil verify -quiet "$1"
}

publish_app() {
    local destination="$out/Better Git.app"
    local previous="$stage/previous.app"
    if [[ -e "$destination" ]]; then
        mv "$destination" "$previous"
    fi
    if ! mv "$app" "$destination"; then
        if [[ -e "$previous" ]] && ! mv "$previous" "$destination"; then
            trap - EXIT
            echo "Previous app retained at $previous" >&2
        fi
        return 1
    fi
    echo "Created $destination"
}

assemble_app
sign_app
if [[ ${3:-} != --app-only ]]; then
    arch=$(lipo -archs "$binary")
    dmg="Better-Git-$version-$arch.dmg"
    create_disk_image "$stage/$dmg"
    mv -f "$stage/$dmg" "$out/$dmg"
    echo "Created $out/$dmg"
fi
publish_app
