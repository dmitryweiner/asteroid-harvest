#!/bin/sh
# Собирает веб-версию в target/web. С ключом --serve ещё и открывает её на http://localhost:8123.
#
#   scripts/web.sh [--serve]
#
# Нужны цель wasm32-unknown-unknown (rustup target add wasm32-unknown-unknown) и программа wasm-bindgen той же версии, что
# в Cargo.lock.
set -e
cd "$(dirname "$0")/.."
wanted=$(scripts/web_bindgen_version.sh)
found=$(wasm-bindgen --version 2>/dev/null | cut -d' ' -f2 || true)
if [ "$wanted" != "$found" ]; then
    echo "Нужен wasm-bindgen $wanted, а есть «$found»: cargo install wasm-bindgen-cli --version $wanted" >&2
    exit 1
fi
cargo build --release --target wasm32-unknown-unknown -p asteroid-harvest
rm -rf target/web
mkdir -p target/web
wasm-bindgen --target web --no-typescript --out-dir target/web \
    target/wasm32-unknown-unknown/release/asteroid-harvest.wasm
cp web/* target/web/
ls -l target/web
if [ "$1" = "--serve" ]; then
    python3 -m http.server 8123 --directory target/web
fi
