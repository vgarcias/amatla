#!/bin/sh
# Builds Amatla.app (Apple Silicon + Intel in one) and a zip.
# Run on a Mac with Rust installed (https://rustup.rs):   sh packaging/build-macos.sh
set -e
cd "$(dirname "$0")/.."
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

OUT=dist/macos
APP="$OUT/Amatla.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create -output "$APP/Contents/MacOS/amatla" \
  target/aarch64-apple-darwin/release/amatla target/x86_64-apple-darwin/release/amatla

# Icon
"$APP/Contents/MacOS/amatla" --icon-png "$OUT/icon.png"
ICONSET="$OUT/Amatla.iconset"
mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  sips -z $s $s "$OUT/icon.png" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  if [ $d -le 512 ]; then
    sips -z $d $d "$OUT/icon.png" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
  fi
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/Amatla.icns"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Amatla</string>
  <key>CFBundleDisplayName</key><string>Amatla</string>
  <key>CFBundleIdentifier</key><string>com.amatla.linkedinstudio</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleExecutable</key><string>amatla</string>
  <key>CFBundleIconFile</key><string>Amatla</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST

# Ad-hoc signature so macOS lets it start (right-click > Open the first time).
codesign --force --deep -s - "$APP" || true
cp packaging/README.txt "$OUT/"
(cd "$OUT" && ditto -c -k --keepParent Amatla.app Amatla-macos.zip)
echo "Done: $OUT/Amatla-macos.zip"
