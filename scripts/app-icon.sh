#!/usr/bin/env bash
# Regenerates the app icons from packaging/macos/AppIcon.svg (a placeholder until a designed
# icon exists): packaging/macos/AppIcon.icns and packaging/linux/icons/<size>.png, 16 to 512.
# The SVG holds the logo on the macOS icon grid: a 824 px rounded square inset 100 px on a
# 1024 px canvas. Linux icons are cropped to the tile, so they have no transparent margin.
# Needs rsvg-convert (`brew install librsvg`) and iconutil, which ships with macOS.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

SRC=packaging/macos/AppIcon.svg
OUT=packaging/macos/AppIcon.icns
LINUX=packaging/linux/icons

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
iconset=$work/AppIcon.iconset
mkdir -p "$iconset" "$LINUX"

for size in 16 32 128 256 512; do
  rsvg-convert -w "$size" -h "$size" "$SRC" -o "$iconset/icon_${size}x${size}.png"
  rsvg-convert -w $((size * 2)) -h $((size * 2)) "$SRC" -o "$iconset/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$iconset" -o "$OUT"

# The tile fills the Linux icon: render the 824 px square at the target size.
sed 's/width="1024" height="1024" viewBox="0 0 1024 1024"/width="824" height="824" viewBox="100 100 824 824"/' "$SRC" > "$work/tile.svg"
for size in 16 32 48 64 128 256 512; do
  rsvg-convert -w "$size" -h "$size" "$work/tile.svg" -o "$LINUX/$size.png"
done
