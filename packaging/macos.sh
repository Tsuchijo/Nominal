#!/bin/bash
# Run from a Mac with Rust and Xcode Command Line Tools. Builds for both kinds of
# Mac, or only for those named: bash packaging/macos.sh aarch64
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=12.0
export CARGO_TARGET_DIR="$PWD/target"
[ $# -gt 0 ] || set -- aarch64 x86_64
args=() built=()
for arch; do
    rustup target add "$arch-apple-darwin"
    args+=(--target "$arch-apple-darwin")
    built+=("target/$arch-apple-darwin/release/nominal")
done
cargo build --locked --release "${args[@]}"
out=$(mktemp -d "$PWD/target/nominal.XXXXXX")
app="$out/Nominal.app"
mkdir -p "$app/Contents/"{MacOS,Resources}
cp packaging/Info.plist "$app/Contents/"
cp packaging/Nominal.icns "$app/Contents/Resources/"
lipo -create "${built[@]}" -output "$app/Contents/MacOS/Nominal"
codesign --force --sign - "$app"
codesign --verify --strict --all-architectures "$app"
ditto -c -k --keepParent "$app" "$out/Nominal-macOS.zip"
echo "$out"
