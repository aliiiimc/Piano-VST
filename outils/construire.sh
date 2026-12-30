#!/bin/sh
# Construit dist/Tine73.app sur ce Mac (puce Apple), avec une signature locale.
set -eu
cd "$(dirname "$0")/.."
PATH="$HOME/.cargo/bin:$PATH"
export MACOSX_DEPLOYMENT_TARGET=11.0
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release --locked --bin Tine73
A=dist/Tine73.app
rm -rf "$A"
mkdir -p "$A/Contents/MacOS" "$A/Contents/Resources"
cp target/release/Tine73 "$A/Contents/MacOS/"
cp -R assets "$A/Contents/Resources/sons"
cp CREDITS.md LICENCES.txt "$A/Contents/Resources/"
if [ ! -f outils/Tine73.icns ]; then
  I=target/Tine73.iconset; mkdir -p "$I"
  cargo run --release --locked --example icone -- "$I/icon_512x512@2x.png"
  for s in 16 32 128 256 512; do
    sips -z $s $s "$I/icon_512x512@2x.png" --out "$I/icon_${s}x${s}.png" >/dev/null
    [ $s = 512 ] || sips -z $((s*2)) $((s*2)) "$I/icon_512x512@2x.png" --out "$I/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns "$I" -o outils/Tine73.icns
fi
cp outils/Tine73.icns "$A/Contents/Resources/"
cat > "$A/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Tine73</string>
<key>CFBundleDisplayName</key><string>Tine73</string>
<key>CFBundleIdentifier</key><string>app.tine73.piano</string>
<key>CFBundleExecutable</key><string>Tine73</string>
<key>CFBundleIconFile</key><string>Tine73</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$V</string>
<key>CFBundleVersion</key><string>3</string>
<key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
<key>CFBundleDevelopmentRegion</key><string>fr</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>LSApplicationCategoryType</key><string>public.app-category.music</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
codesign --force --sign - "$A"
codesign --verify --strict "$A"
cp LISEZMOI.txt CREDITS.md LICENCES.txt dist/
du -sh "$A"
