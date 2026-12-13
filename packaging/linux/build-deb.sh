#!/bin/sh
# Membuat paket .deb dari target/release. Pakai: packaging/linux/build-deb.sh VERSI FOLDER_HASIL
set -e
versi=$1 hasil=$2
isi=$(mktemp -d)
trap 'rm -rf "$isi"' EXIT
chmod 755 "$isi"
install -Dm755 target/release/spotify-rust "$isi/usr/bin/spotify-rust"
install -Dm644 packaging/linux/spotify-rust.desktop "$isi/usr/share/applications/spotify-rust.desktop"
install -Dm644 assets/icons/linux.png "$isi/usr/share/icons/hicolor/256x256/apps/spotify-rust.png"
install -Dm644 assets/icons/icon.svg "$isi/usr/share/icons/hicolor/scalable/apps/spotify-rust.svg"
mkdir "$isi/DEBIAN"
# Selain libc, pustakanya dimuat saat program berjalan.
cat > "$isi/DEBIAN/control" <<CONTROL
Package: spotify-rust
Version: $versi
Architecture: amd64
Maintainer: DzakaAl <121382679+DzakaAl@users.noreply.github.com>
Section: sound
Priority: optional
Installed-Size: $(du -sk "$isi/usr" | cut -f1)
Depends: libc6 (>= 2.35), libgcc-s1, libfontconfig1, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libx11-6, libx11-xcb1, libxcursor1, libxi6
Recommends: gnome-keyring | kwalletmanager, xdg-utils
Description: Klien Spotify ringan
 Memutar musik lewat Spotify Soloist. Butuh Spotify Premium.
CONTROL
mkdir -p "$hasil"
dpkg-deb --root-owner-group --build "$isi" "$hasil/spotify-rust-$versi-linux-amd64.deb"
