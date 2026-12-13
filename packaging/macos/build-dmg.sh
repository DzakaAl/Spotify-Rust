#!/bin/sh
# Membuat .dmg dari target/release. Pakai: packaging/macos/build-dmg.sh VERSI FOLDER_HASIL
#
# Nama aplikasinya "Spotify Rust" supaya tidak menimpa Spotify.app yang resmi.
set -e
versi=$1 hasil=$2
isi=$(mktemp -d)
trap 'rm -rf "$isi"' EXIT
app="$isi/Spotify Rust.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources" "$hasil"
cp target/release/spotify-rust "$app/MacOS/"
cp assets/icons/macos.icns "$app/Resources/icon.icns"
cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Spotify Rust</string>
<key>CFBundleIdentifier</key><string>io.github.dzakaal.spotify-rust</string>
<key>CFBundleExecutable</key><string>spotify-rust</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>$versi</string>
<key>CFBundleShortVersionString</key><string>$versi</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
plutil -lint "$app/Info.plist"
# Tanda tangan lokal; wajib di Apple Silicon, tetapi bukan pengganti sertifikat Apple.
codesign --force --sign - "$isi/Spotify Rust.app"
codesign --verify --strict "$isi/Spotify Rust.app"
ln -s /Applications "$isi/Applications"
hdiutil create -volname "Spotify Rust" -srcfolder "$isi" -format UDZO -ov \
    "$hasil/spotify-rust-$versi-macos-arm64.dmg"
