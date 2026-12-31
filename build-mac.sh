#!/bin/bash
# Builds "Vídeo Falante.app" for every Mac (Apple Silicon and Intel) in dist/,
# plus Video-Falante-Mac.dmg and Video-Falante-Mac.zip to share it.
# Run it on a Mac from this folder:   ./build-mac.sh
# Needs Rust (https://rustup.rs). Everything else comes with macOS.
set -euo pipefail
cd "$(dirname "$0")"

APP_NAME="Vídeo Falante"
BIN="video-falante"
BUNDLE_ID="app.videofalante.mac"
VERSION="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
# GitHub sets VF_BUILD to its build number; it shows in the app and in Finder's info.
BUILD="${VF_BUILD:-$VERSION}"

if [ "$(uname)" != "Darwin" ]; then
  echo "Este roteiro precisa rodar num Mac." >&2
  exit 1
fi

rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

# A fresh output folder each time (dist/ only holds what this script makes).
OUT="dist"
APP="$OUT/$APP_NAME.app"
if [ -d "$OUT" ]; then
  mv "$OUT" "$(mktemp -d)/old-dist"
fi
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

# One program that runs natively on both kinds of Mac.
lipo -create \
  "target/aarch64-apple-darwin/release/$BIN" \
  "target/x86_64-apple-darwin/release/$BIN" \
  -output "$APP/Contents/MacOS/$BIN"

# Icon: every size macOS asks for, made from assets/icon.png with built-in tools.
ICONSET="$(mktemp -d)/AppIcon.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s assets/icon.png --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z $d $d assets/icon.png --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/AppIcon.icns"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$APP_NAME</string>
  <key>CFBundleDisplayName</key><string>$APP_NAME</string>
  <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
  <key>CFBundleExecutable</key><string>$BIN</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$BUILD</string>
  <key>CFBundleDevelopmentRegion</key><string>pt-BR</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.video</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>NSRequiresAquaSystemAppearance</key><false/>
</dict>
</plist>
PLIST

# A local ("ad-hoc") signature so Apple Silicon Macs run it.
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"

# Two ways to download it (plain file names, so every browser keeps them):
#  - Video-Falante-Mac.dmg: open it and drag the app to Applications;
#  - Video-Falante-Mac.zip: the same app, in case the disk image won't open.
( cd "$OUT" && ditto -c -k --keepParent "$APP_NAME.app" Video-Falante-Mac.zip )

STAGE="$(mktemp -d)/$APP_NAME"
mkdir -p "$STAGE"
ditto "$APP" "$STAGE/$APP_NAME.app"
ln -s /Applications "$STAGE/Aplicativos"
for attempt in 1 2 3 4; do
  if hdiutil create -volname "$APP_NAME" -srcfolder "$STAGE" -ov -format UDZO "$OUT/Video-Falante-Mac.dmg" >/dev/null; then
    break
  fi
  echo "hdiutil falhou (tentativa $attempt); tentando de novo..." >&2
  sleep 5
done

echo "Pronto: $APP"
ls -la "$OUT"
