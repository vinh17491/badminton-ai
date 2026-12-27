#!/usr/bin/env bash
# Build bản web vào target/site. Cần: rustup target wasm32-unknown-unknown, wasm-bindgen-cli
# đúng phiên bản wasm-bindgen trong Cargo.lock.
set -euo pipefail
cd "$(dirname "$0")/.."
export RUSTFLAGS='--cfg getrandom_backend="wasm_js"'
# FAST=1: build nhanh để thử trên máy (file to hơn).
if [ -z "${FAST:-}" ]; then
  export CARGO_PROFILE_RELEASE_OPT_LEVEL=s CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
fi
cargo build --release -p badminton-app --target wasm32-unknown-unknown --no-default-features --features web --target-dir target/web
OUT=target/site
rm -rf "$OUT"; mkdir -p "$OUT"
wasm-bindgen --target web --no-typescript --out-name app --out-dir "$OUT" target/web/wasm32-unknown-unknown/release/badminton-app.wasm
cp web/index.html web/manifest.webmanifest web/*.png "$OUT/"
mkdir -p "$OUT/photo" "$OUT/art"; cp apps/app/assets/photos/*.webp "$OUT/photo/"; cp apps/app/assets/art/*.webp "$OUT/art/"
cd "$OUT"
FILES=$(find . -type f | sort | sed 's/.*/"&"/' | paste -sd, -)
VERSION=$(find . -type f | sort | xargs cat | sha256sum | cut -c1-16)
sed -e "s|__VERSION__|$VERSION|" -e "s|__FILES__|[\"./\",$FILES]|" ../../web/sw.js > sw.js
ls -la; echo "phiên bản $VERSION"
