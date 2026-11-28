#!/usr/bin/env bash
# Builds the Linux release files for this machine's architecture (x64 or arm64) into dist/:
#
#   namechanger-<version>-linux-<arch>.tar.gz        both binaries, .desktop file, icons, licenses
#   NameChanger-<version>-<arch>.AppImage            the same in an AppImage, when appimagetool
#                                                    is on PATH
#
#   scripts/package-linux.sh                build, then package
#   scripts/package-linux.sh --skip-build   package the release binaries already built
#
# CI runs it on one x64 and one arm64 runner and installs appimagetool first: download the
# continuous build for the runner's architecture from
# https://github.com/AppImage/appimagetool/releases and `chmod +x` it onto PATH (on runners
# without FUSE it runs with `--appimage-extract-and-run`, set APPIMAGE_EXTRACT_AND_RUN=1).
# Without it the tarball is still built and the script says so.
#
# The AppImage bundles no libraries: the app loads Wayland, X11, Vulkan and fontconfig from the
# host, as the tarball does.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

OUT=dist
PACKAGING=packaging/linux

fail() {
  echo "package-linux: $*" >&2
  exit 1
}

build=true
for arg in "$@"; do
  case "$arg" in
    --skip-build) build=false ;;
    -h | --help) sed -n '2,/^set -euo/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
    *) fail "unknown argument $arg. See scripts/package-linux.sh --help." ;;
  esac
done

[ "$(uname -s)" = Linux ] || fail "the Linux files are built on Linux"
arch=$(uname -m)
case "$arch" in
  x86_64 | aarch64) ;;
  *) fail "unsupported architecture $arch" ;;
esac

# A same-day release has the crate version YY.M.D-N and the file version YY.M.D.N.
crate_version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n1)
version=$(printf '%s' "$crate_version" | sed -E 's/^([0-9]+\.[0-9]+\.[0-9]+)-([0-9]+)$/\1.\2/')
target_dir=$(cargo metadata --format-version 1 --no-deps | jq -r .target_directory)

if $build; then
  cargo build --release --locked -p namechanger-app -p namechanger-cli
fi
for bin in namechanger-app namechanger; do
  [ -x "$target_dir/release/$bin" ] || fail "no release build of $bin in $target_dir/release"
done

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# One tree in the /usr layout serves the tarball (unpack into a prefix) and the AppImage.
name="namechanger-$version-linux-$arch"
root="$work/$name"
install -d "$root/bin" "$root/share/applications" "$root/share/licenses/namechanger"
install -m 755 "$target_dir/release/namechanger-app" "$target_dir/release/namechanger" "$root/bin/"
install -m 644 "$PACKAGING/namechanger.desktop" "$root/share/applications/"
for icon in "$PACKAGING"/icons/*.png; do
  size=$(basename "$icon" .png)
  install -D -m 644 "$icon" "$root/share/icons/hicolor/${size}x${size}/apps/namechanger.png"
done
install -m 644 LICENSE THIRD-PARTY-LICENSES.md "$root/share/licenses/namechanger/"

mkdir -p "$OUT"
tar -czf "$OUT/$name.tar.gz" -C "$work" "$name"
echo "Built $OUT/$name.tar.gz ($(du -h "$OUT/$name.tar.gz" | cut -f1))."

if ! command -v appimagetool >/dev/null; then
  echo "package-linux: appimagetool is not on PATH, skipping the AppImage" >&2
  exit 0
fi
appdir="$work/NameChanger.AppDir"
mkdir -p "$appdir/usr"
cp -R "$root/bin" "$root/share" "$appdir/usr/"
cp "$PACKAGING/namechanger.desktop" "$appdir/namechanger.desktop"
cp "$PACKAGING/icons/256.png" "$appdir/namechanger.png"
cat > "$appdir/AppRun" <<'APPRUN'
#!/bin/sh
exec "$(dirname "$(readlink -f "$0")")/usr/bin/namechanger-app" "$@"
APPRUN
chmod 755 "$appdir/AppRun"
image="$OUT/NameChanger-$version-$arch.AppImage"
ARCH=$arch appimagetool "$appdir" "$image"
echo "Built $image ($(du -h "$image" | cut -f1))."
