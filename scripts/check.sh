#!/bin/sh
# Формат, clippy без единого предупреждения и все тесты. То же самое проверяет CI.
# Запускать перед каждым коммитом.
#
#   scripts/check.sh
set -e
cd "$(dirname "$0")/.."
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
