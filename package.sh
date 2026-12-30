#!/bin/sh
# Tests and builds VoiceRust, then writes dist/VoiceRust.app and a disk image
# for Apple silicon and Intel.
set -eu
cd "$(dirname "$0")"
./build.sh
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
export MACOSX_DEPLOYMENT_TARGET=12.0
set -- aarch64-apple-darwin x86_64-apple-darwin
rustup target add "$@"
for target in "$@"; do
    cargo build --release --locked --bin voicerust --target "$target"
done
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=dist/VoiceRust.app
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p dist
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/voicerust" \
    target/aarch64-apple-darwin/release/voicerust target/x86_64-apple-darwin/release/voicerust
sed "s/@VERSION@/$version/" assets/Info.plist > "$app/Contents/Info.plist"
cp assets/THIRD-PARTY.txt "$app/Contents/Resources/"

icons="$work/VoiceRust.iconset"
mkdir "$icons"
for side in 16 32 128 256; do
    sips -z $side $side assets/logo.png --out "$icons/icon_${side}x${side}.png" >/dev/null
    sips -z $((side * 2)) $((side * 2)) assets/logo.png --out "$icons/icon_${side}x${side}@2x.png" >/dev/null
done
cp assets/logo.png "$icons/icon_512x512.png"
iconutil -c icns "$icons" -o "$app/Contents/Resources/VoiceRust.icns"

# Set CODESIGN_IDENTITY to a Developer ID to sign for other Macs. The default
# local signature makes macOS ask for the microphone again after each build.
codesign --force --sign "${CODESIGN_IDENTITY:--}" "$app"
codesign --verify --strict "$app"

image="dist/VoiceRust-$version.dmg"
mkdir "$work/image"
cp -R "$app" "$work/image/"
cp PRIVACY.md "$work/image/Privacy.txt"
cp TERMS.md "$work/image/Terms.txt"
ln -s /Applications "$work/image/Applications"
hdiutil create -quiet -ov -volname VoiceRust -srcfolder "$work/image" -format UDZO "$image"
ls -lh "$image"
