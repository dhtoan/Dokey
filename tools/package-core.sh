#!/bin/bash
# Packages Dokey Core for one platform: the command-line tool, the C library
# and its header.
#
#   tools/package-core.sh linux-x64 x86_64-unknown-linux-gnu
#   tools/package-core.sh macos-universal x86_64-apple-darwin aarch64-apple-darwin
#
# -> dist/dokey-core-<version>-<name>.tar.gz (.zip for Windows). With several
# targets (macOS) the binaries are joined into universal ones.
#
# Copyright (c) 2026 Do Huy Toan. All rights reserved.
set -euo pipefail

NAME="$1"
shift
cd "$(dirname "$0")/.."

VERSION="$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)"
PKG="dokey-core-$VERSION-$NAME"
OUT="pkg/$PKG"
rm -rf "$OUT"
mkdir -p "$OUT/bin" "$OUT/lib" "$OUT/include/dokey" "$OUT/share/doc/dokey" dist

for target in "$@"; do
    rustup target add "$target"
    cargo build --release --locked -p dokey-cli -p dokey-capi --target "$target"
done

# Copies one build product, or joins it across targets (macOS).
collect() { # <file in target/<triple>/release> <destination>
    if [ "$#" -ne 2 ]; then echo "collect: file destination" >&2; exit 2; fi
    local inputs=()
    for target in "${TARGETS[@]}"; do inputs+=("target/$target/release/$1"); done
    if [ "${#inputs[@]}" -gt 1 ]; then
        lipo -create "${inputs[@]}" -output "$2"
    else
        cp "${inputs[0]}" "$2"
    fi
}
TARGETS=("$@")

case "$1" in
*windows*)
    collect dokey-cli.exe "$OUT/bin/dokey-cli.exe"
    collect dokey.dll "$OUT/bin/dokey.dll"
    collect dokey.dll.lib "$OUT/lib/dokey.dll.lib" # import library for dokey.dll
    collect dokey.lib "$OUT/lib/dokey.lib"         # static library
    ;;
*apple*)
    collect dokey-cli "$OUT/bin/dokey-cli"
    collect libdokey.a "$OUT/lib/libdokey.a"
    collect libdokey.dylib "$OUT/lib/libdokey.dylib"
    install_name_tool -id @rpath/libdokey.dylib "$OUT/lib/libdokey.dylib"
    codesign --force --sign - "$OUT/lib/libdokey.dylib"
    lipo -info "$OUT/bin/dokey-cli"
    ;;
*)
    collect dokey-cli "$OUT/bin/dokey-cli"
    collect libdokey.a "$OUT/lib/libdokey.a"
    collect libdokey.so "$OUT/lib/libdokey.so"
    ;;
esac

cp include/dokey/dokey.h "$OUT/include/dokey/"
cp README.md SPEC.md LICENSE "$OUT/share/doc/dokey/"

# The packaged tool must run and type Vietnamese (not on a cross-built one).
if "$OUT/bin/dokey-cli" --version >/dev/null 2>&1; then
    typed="$("$OUT/bin/dokey-cli" "Vieetj Nam")"
    [ "$typed" = "Việt Nam" ] || { echo "dokey-cli typed '$typed'" >&2; exit 1; }
    echo "dokey-cli $("$OUT/bin/dokey-cli" --version): $typed"
fi

case "$1" in
*windows*) (cd pkg && 7z a -tzip "../dist/$PKG.zip" "$PKG" >/dev/null) ;;
*) tar -C pkg -czf "dist/$PKG.tar.gz" "$PKG" ;;
esac
ls -la dist
