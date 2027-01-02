#!/bin/sh
# Печатает версию wasm-bindgen из Cargo.lock: программа для сборки веб-версии должна быть точно такой же.
#
#   scripts/web_bindgen_version.sh
cd "$(dirname "$0")/.."
awk '/^name = "wasm-bindgen"$/ { getline; gsub(/version = |"/, ""); print }' Cargo.lock
