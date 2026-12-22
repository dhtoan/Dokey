#!/bin/bash
# Builds Dokey.app (Universal: x86_64 for macOS 10.13+, arm64 for macOS 11+)
# with Rust and the Command Line Tools: cargo, lipo, iconutil, codesign. No Xcode needed.
#
#   apps/macos/build.sh            # -> apps/macos/build/Dokey.app
#   apps/macos/build.sh --dmg      # also -> apps/macos/build/Dokey-<version>.dmg
#   VERSION=0.2.0 ARCHS="x86_64" apps/macos/build.sh
#
# Copyright (c) 2026 Do Huy Toan. All rights reserved.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
OUT="$HERE/build"
APP="$OUT/Dokey.app"
# The version of the workspace: `version = "..."` under [workspace.package] in the root Cargo.toml.
WORKSPACE_VERSION="$(awk '
    /^\[/ { in_package = ($0 == "[workspace.package]") }
    in_package && /^version[ \t]*=/ { gsub(/^[^"]*"|".*$/, ""); print; exit }
' "$ROOT/Cargo.toml")"
VERSION="${VERSION:-$WORKSPACE_VERSION}"
[ -n "$VERSION" ] || { echo "error: no version in $ROOT/Cargo.toml; set VERSION" >&2; exit 1; }
BUILD="${BUILD:-$(git -C "$ROOT" rev-list --count HEAD 2>/dev/null || echo 1)}"
ARCHS="${ARCHS:-x86_64 arm64}"
MAKE_DMG=0
[ "${1:-}" = "--dmg" ] && MAKE_DMG=1

command -v cargo >/dev/null 2>&1 || { echo "error: cargo not found; install Rust from https://rustup.rs" >&2; exit 1; }
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"

min_os() { [ "$1" = arm64 ] && echo 11.0 || echo 10.13; }
triple() { [ "$1" = arm64 ] && echo aarch64-apple-darwin || echo "$1-apple-darwin"; }

rm -rf "$OUT"
mkdir -p "$OUT/obj"

binaries=()
for arch in $ARCHS; do
    min="$(min_os "$arch")"
    target="$(triple "$arch")"
    # The standard library of the other architecture, when rustup manages the toolchain.
    if command -v rustup >/dev/null 2>&1 && ! rustup target list --installed | grep -qx "$target"; then
        rustup target add "$target"
    fi
    echo "==> Dokey ($arch, macOS $min+)"
    MACOSX_DEPLOYMENT_TARGET="$min" cargo build --release -p dokey-macos --target "$target" \
        --manifest-path "$ROOT/Cargo.toml" --target-dir "$TARGET_DIR"
    cp "$TARGET_DIR/$target/release/Dokey" "$OUT/obj/Dokey-$arch"
    binaries+=("$OUT/obj/Dokey-$arch")
done

echo "==> Bundle"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create "${binaries[@]}" -output "$APP/Contents/MacOS/Dokey"
sed -e "s/@VERSION@/$VERSION/" -e "s/@BUILD@/$BUILD/" "$HERE/Resources/Info.plist" > "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"
cp "$ROOT/LICENSE" "$APP/Contents/Resources/LICENSE.txt"

echo "==> Icon"
"$APP/Contents/MacOS/Dokey" --make-iconset "$OUT/obj/AppIcon.iconset"
iconutil -c icns "$OUT/obj/AppIcon.iconset" -o "$APP/Contents/Resources/AppIcon.icns"

echo "==> Sign (ad-hoc)"
codesign --force --deep --sign - --timestamp=none "$APP"
codesign --verify --deep --strict "$APP"

echo "==> Self-test"
"$APP/Contents/MacOS/Dokey" --self-test

lipo -info "$APP/Contents/MacOS/Dokey"
echo "Built $APP ($VERSION, build $BUILD)"

if [ "$MAKE_DMG" = 1 ]; then
    echo "==> Disk image"
    STAGE="$OUT/dmg"
    DMG="$OUT/Dokey-$VERSION.dmg"
    mkdir -p "$STAGE"
    cp -R "$APP" "$STAGE/"
    cp "$ROOT/LICENSE" "$STAGE/LICENSE.txt"
    ln -s /Applications "$STAGE/Applications"
    hdiutil create -volname "Dokey $VERSION" -srcfolder "$STAGE" -fs HFS+ -format UDZO -ov "$DMG" >/dev/null
    rm -rf "$STAGE"
    echo "Built $DMG"
fi
