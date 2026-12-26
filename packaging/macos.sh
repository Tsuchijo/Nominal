#!/bin/bash
# Run from a Mac with Rust and Xcode Command Line Tools.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=12.0
export CARGO_TARGET_DIR="$PWD/target"
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --locked --release --target aarch64-apple-darwin --target x86_64-apple-darwin
out=$(mktemp -d "$PWD/target/nominal.XXXXXX")
app="$out/Nominal.app"
mkdir -p "$app/Contents/"{MacOS,Resources}
cp packaging/Info.plist "$app/Contents/"
cp packaging/Nominal.icns "$app/Contents/Resources/"
lipo -create target/{aarch64,x86_64}-apple-darwin/release/nominal -output "$app/Contents/MacOS/Nominal"
codesign --force --sign - "$app"
codesign --verify --strict --all-architectures "$app"
ditto -c -k --keepParent "$app" "$out/Nominal-macOS.zip"
echo "$out"
