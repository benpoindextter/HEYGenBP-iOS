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

# What goes to the person (or anyone they share it with): the app plus a short guide.
STAGE="$(mktemp -d)/$APP_NAME"
mkdir -p "$STAGE"
ditto "$APP" "$STAGE/$APP_NAME.app"
cat > "$STAGE/LEIA - Como abrir.txt" <<'GUIDE'
VÍDEO FALANTE PARA MAC — COMO INSTALAR E ABRIR

1. Arraste "Vídeo Falante" para a pasta Aplicativos.

2. Abra o app (pelo Launchpad ou pela pasta Aplicativos).
   Na primeira vez o Mac avisa que não conseguiu verificar o app, porque ele não vem da App Store.
   É normal. Para liberar:
   - macOS 15 (Sequoia) ou mais novo: clique em OK, abra Ajustes do Sistema > Privacidade e
     Segurança, role até o fim e clique em "Abrir Mesmo Assim". Confirme com sua senha.
   - macOS 14 ou mais antigo: clique com o botão direito no app, escolha "Abrir" e confirme.
   Só precisa fazer isso uma vez.

   Se mesmo assim não abrir, abra o Terminal e cole esta linha (depois aperte Enter):
       xattr -dr com.apple.quarantine "/Applications/Vídeo Falante.app"

3. No app, clique em "Conectar HeyGen" e entre com a SUA conta do HeyGen no navegador.
   Quando aparecer "HeyGen conectado!", volte para o app.

4. Escolha a foto e o áudio, 9:16 ou 16:9, 720p ou 1080p, e clique em "Adicionar à fila".
   Os vídeos prontos vão para a pasta Filmes > HeyGen.

Se algo der errado: clique em "Copiar relatório" (embaixo, à esquerda) e mande o texto
para quem te passou o app.

Funciona em Macs com Apple Silicon (M1, M2, M3, M4...) e Intel, macOS 11 ou mais novo.
GUIDE

# Two ways to download it (plain file names, so every browser and chat app keeps them):
#  - Video-Falante-Mac.dmg: open it and drag the app to Applications;
#  - Video-Falante-Mac.zip: the same app and guide, in case the disk image won't open.
ZIP_PATH="$(pwd)/$OUT/Video-Falante-Mac.zip"
( cd "$(dirname "$STAGE")" && ditto -c -k --keepParent "$APP_NAME" "$ZIP_PATH" )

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
