#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
OUT=dist
APP="$OUT/Purged.app"
DMG="$OUT/Purged-$VERSION-macos.dmg"

if [ -z "${BIN:-}" ]; then
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  cargo build --release --locked -p cleaner --target aarch64-apple-darwin
  cargo build --release --locked -p cleaner --target x86_64-apple-darwin
  mkdir -p "$OUT"
  lipo -create -output "$OUT/purged" \
    target/aarch64-apple-darwin/release/purged \
    target/x86_64-apple-darwin/release/purged
  BIN="$OUT/purged"
fi

rm -rf "${APP:?}" "${DMG:?}" "$OUT/dmg"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/purged"
cp packaging/macos/Purged.icns "$APP/Contents/Resources/Purged.icns"
sed "s/__VERSION__/$VERSION/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"
codesign --force --deep --sign - "$APP"

mkdir -p "$OUT/dmg"
cp -R "$APP" "$OUT/dmg/"
ln -s /Applications "$OUT/dmg/Applications"
hdiutil create -volname Purged -srcfolder "$OUT/dmg" -ov -format UDZO "$DMG"
rm -rf "${OUT:?}/dmg"
echo "$DMG"
