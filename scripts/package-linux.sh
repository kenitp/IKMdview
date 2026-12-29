#!/bin/sh
# Builds the release binary, tar.gz, and Ubuntu/Debian .deb.
set -eu
root=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
cd "$root"
version=$("$root/scripts/version.sh")
if [ -z "$version" ]; then
    echo "version not found in Cargo.toml" >&2
    exit 1
fi
cargo build --release
target_dir=${CARGO_TARGET_DIR:-"$root/target"}
case "$target_dir" in
    /*) ;;
    *) target_dir="$root/$target_dir" ;;
esac
release_dir="$target_dir/release"
if [ ! -f "$release_dir/ikmdview" ]; then
    echo "missing release binary: $release_dir/ikmdview" >&2
    exit 1
fi
arch=$(uname -m)
case "$arch" in
    x86_64) deb_arch=amd64 ;;
    aarch64) deb_arch=arm64 ;;
    arm64)
        arch=aarch64
        deb_arch=arm64
        ;;
    *)
        echo "unsupported architecture: $arch" >&2
        exit 1
        ;;
esac
out="$root/target/dist"
mkdir -p "$out"
archive="$out/IkMdView-${version}-linux-${arch}.tar.gz"
tar -C "$release_dir" -czf "$archive" ikmdview
echo "$archive"

if ! command -v dpkg-deb >/dev/null 2>&1; then
    echo "dpkg-deb not found (install dpkg-dev)" >&2
    exit 1
fi

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
pkg="$stage/ikmdview"
mkdir -p \
    "$pkg/DEBIAN" \
    "$pkg/usr/bin" \
    "$pkg/usr/share/applications" \
    "$pkg/usr/share/icons/hicolor/256x256/apps" \
    "$pkg/usr/share/icons/hicolor/64x64/apps" \
    "$pkg/usr/share/doc/ikmdview"

install -m 755 "$release_dir/ikmdview" "$pkg/usr/bin/ikmdview"
ln -s ikmdview "$pkg/usr/bin/ikm"
install -m 644 "$root/packaging/linux/ikmdview.desktop" "$pkg/usr/share/applications/ikmdview.desktop"
install -m 644 "$root/assets/icon-256.png" \
    "$pkg/usr/share/icons/hicolor/256x256/apps/ikmdview.png"
install -m 644 "$root/assets/icon-64.png" \
    "$pkg/usr/share/icons/hicolor/64x64/apps/ikmdview.png"

printf '%s\n' \
    'IkMdView' \
    '' \
    'Lightweight Markdown viewer.' \
    "https://github.com/kenitp/IKMdview" \
    >"$pkg/usr/share/doc/ikmdview/README"

size=$(du -sk "$pkg" | cut -f1)
cat >"$pkg/DEBIAN/control" <<EOF
Package: ikmdview
Version: ${version}
Section: utils
Priority: optional
Architecture: ${deb_arch}
Installed-Size: ${size}
Depends: libxcb1, libxkbcommon0, libxkbcommon-x11-0, libgl1
Maintainer: IkMdView <https://github.com/kenitp/IKMdview>
Description: Lightweight Markdown viewer
 Fast, low-memory tabbed Markdown viewer with GFM support.
EOF

deb="$out/IkMdView-${version}-linux-${arch}.deb"
dpkg-deb --root-owner-group --build "$pkg" "$deb"
echo "$deb"
