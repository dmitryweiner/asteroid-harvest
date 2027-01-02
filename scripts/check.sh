#!/bin/sh
# Формат, clippy без единого предупреждения и все тесты. То же самое проверяет CI.
# Веб-версию проверяет clippy, если установлена цель wasm32-unknown-unknown. Собирает её scripts/web.sh.
# Запускать перед каждым коммитом.
#
#   scripts/check.sh
set -e
cd "$(dirname "$0")/.."
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
if [ -d "$(rustc --print sysroot)/lib/rustlib/wasm32-unknown-unknown" ]; then
    cargo clippy -p asteroid-harvest --target wasm32-unknown-unknown -- -D warnings
fi
cargo test --workspace
