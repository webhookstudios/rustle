#!/bin/sh
# Builds dist/rustle_<version>_<arch>.deb from a release build. Needs cargo and dpkg-deb.
set -e

ROOT="$(cd "$(dirname "$0")" && pwd)"
PKG=rustle
APP_ID=io.github.webhookstudios.Rustle
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1 | sed 's/-/~/')"
ARCH="$(dpkg --print-architecture)"

cargo build --release -p rustle --manifest-path "$ROOT/Cargo.toml"

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
install -d "$STAGE/DEBIAN" "$STAGE/usr/bin" "$STAGE/usr/share/applications" \
    "$STAGE/usr/share/icons/hicolor/scalable/apps" "$STAGE/usr/share/icons/hicolor/256x256/apps" \
    "$STAGE/usr/share/doc/$PKG"
install -m 755 "$ROOT/target/release/rustle" "$STAGE/usr/bin/rustle"
install -m 644 "$ROOT/packaging/linux/$APP_ID.desktop" "$STAGE/usr/share/applications/"
install -m 644 "$ROOT/packaging/linux/$APP_ID.svg" "$STAGE/usr/share/icons/hicolor/scalable/apps/"
install -m 644 "$ROOT/app/assets/rustle-256.png" "$STAGE/usr/share/icons/hicolor/256x256/apps/$APP_ID.png"

cat > "$STAGE/usr/share/doc/$PKG/copyright" <<EOT
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: Rustle
Source: https://github.com/webhookstudios/rustle

Files: *
Copyright: $(date +%Y) Kaleb Schuster (webhookstudios)
License: MIT

Files: fonts (built into the program)
Copyright: 2023 The Young Serif Project Authors; 2015 The Public Sans Project Authors
License: OFL-1.1
EOT
chmod 644 "$STAGE/usr/share/doc/$PKG/copyright"

GLIBC="$(objdump -T "$STAGE/usr/bin/rustle" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -Vu | tail -1)"
cat > "$STAGE/DEBIAN/control" <<EOT
Package: $PKG
Version: $VERSION
Architecture: $ARCH
Maintainer: webhookstudios <354619278+webhookstudios@users.noreply.github.com>
Installed-Size: $(du -sk "$STAGE/usr" | cut -f1)
Depends: libc6 (>= $GLIBC), libgcc-s1, libasound2 | libasound2t64, libegl1, libxkbcommon0, libwayland-client0 | libx11-xcb1
Recommends: ffmpeg, xdg-desktop-portal
Section: sound
Priority: optional
Homepage: https://webhookstudioapps.netlify.app
Description: Make music with loops, beats and instruments
 Rustle is a multi-track music studio with a drum step sequencer, piano
 roll, built-in software instruments, a loop library, microphone
 recording, and WAV, MP3, and MIDI export.
 .
 Part of the Sedge family of webhookstudios apps.
EOT

mkdir -p "$ROOT/dist"
OUT="$ROOT/dist/${PKG}_${VERSION}_${ARCH}.deb"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT" >/dev/null
echo "Built $OUT"
