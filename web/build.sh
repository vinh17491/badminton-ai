#!/usr/bin/env bash
# Build bản web vào target/site. Cần: rustup target wasm32-unknown-unknown, wasm-bindgen-cli
# đúng phiên bản wasm-bindgen trong Cargo.lock.
set -euo pipefail
cd "$(dirname "$0")/.."
export RUSTFLAGS='--cfg getrandom_backend="wasm_js"'
# FAST=1: build nhanh để thử trên máy (file to hơn).
if [ -z "${FAST:-}" ]; then
  export CARGO_PROFILE_RELEASE_OPT_LEVEL=s CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
  SLIM="--remove-name-section --remove-producers-section"
fi
# Hai file này chạy qua Function() lúc mở app: sai cú pháp là app sập, mà cargo không báo.
for f in apps/app/src/fx.js apps/app/src/relay.js; do node -e 'new (async()=>{}).constructor("dioxus", require("fs").readFileSync(process.argv[1], "utf8"))' "$f"; done
cargo build --release -p badminton-app --target wasm32-unknown-unknown --no-default-features --features web --target-dir target/web
OUT=target/site
rm -rf "$OUT"; mkdir -p "$OUT"
wasm-bindgen --target web --no-typescript ${SLIM:-} --out-name app --out-dir "$OUT" target/web/wasm32-unknown-unknown/release/badminton-app.wasm
cp web/manifest.webmanifest web/*.png "$OUT/"
cp apps/app/assets/saira-latin-800.woff2 "$OUT/saira.woff2" # chữ của màn chờ
mkdir -p "$OUT/photo" "$OUT/art" "$OUT/clip"; cp apps/app/assets/clips/*.mp4 "$OUT/clip/"; cp apps/app/assets/photos/*.webp "$OUT/photo/"; cp apps/app/assets/art/*.webp "$OUT/art/"
cd "$OUT"
W=../../web
VERSION=$( (find . -type f | sort | xargs cat; cat $W/index.html $W/sw.js) | sha256sum | cut -c1-16)
# Trang gọi sẵn các file nhỏ mà app.js sẽ cần, để khỏi đợi hết vòng này mới hỏi vòng sau.
PRE="<link rel=\"modulepreload\" href=\"app.js?v=$VERSION\">$(grep -oE 'snippets/[^"'"'"']+\.js' app.js | sort -u | sed 's/.*/<link rel="modulepreload" href="&">/' | tr -d '\n')"
sed -e "s|__VERSION__|$VERSION|" -e "s|__WASM_SIZE__|$(wc -c < app_bg.wasm | tr -d ' ')|" -e "s|__PRELOAD__|$PRE|" $W/index.html > index.html
# Mã băm từng file: máy đã có bản cũ chỉ phải tải file nào thật sự đổi.
FILES=$(find . -type f | sort | cut -c3- | while read -r f; do printf '"%s":"%s",' "$f" "$(sha256sum "$f" | cut -c1-16)"; done)
sed -e "s|__VERSION__|$VERSION|" -e "s|__FILES__|{${FILES%,}}|" $W/sw.js > sw.js
ls -la; echo "phiên bản $VERSION"
