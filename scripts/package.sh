#!/usr/bin/env bash
# Собирает релиз для одной системы и печатает пути к готовым файлам в target/package. Запускать на самой этой системе,
# на Windows – в Git Bash. Этим пользуется .github/workflows/release.yml.
#
#   scripts/package.sh linux-x64      .tar.gz и .deb; нужны musl-tools и cargo-deb
#   scripts/package.sh linux-arm64    то же для ARM
#   scripts/package.sh macos-arm64    .tar.gz
#   scripts/package.sh windows-x64    .zip; нужен 7z
#
# Программа для Linux статическая (musl) и работает в любом дистрибутиве. Программа для Mac без подписи разработчика:
# скачанную браузером надо освободить от карантина, как – сказано в README.
set -euo pipefail
cd "$(dirname "$0")/.."

system=${1:?какая система? например, linux-x64}
app=asteroid-harvest
case $system in
  linux-x64) target=x86_64-unknown-linux-musl exe=$app ;;
  linux-arm64) target=aarch64-unknown-linux-musl exe=$app ;;
  macos-arm64) target=aarch64-apple-darwin exe=$app ;;
  windows-x64) target=x86_64-pc-windows-msvc exe=$app.exe ;;
  *) echo "не знаю системы $system" >&2; exit 1 ;;
esac

version=$(scripts/version.sh)
name=${app}_${version}_$system
out=target/package
rm -rf "$out"
mkdir -p "$out/$name"
cargo build --release --target "$target" >&2
cp "target/$target/release/$exe" README.md LICENSE "$out/$name/"

# Программа из архива обязана запускаться.
"$out/$name/$exe" --version >&2

if [[ $system == windows-* ]]; then
  if grep -qi vcruntime140 "$out/$name/$exe"; then
    echo "программе нужен Visual C++ Redistributable" >&2
    exit 1
  fi
  (cd "$out" && 7z a -tzip -bso0 "$name.zip" "$name")
  echo "$out/$name.zip"
else
  tar -czf "$out/$name.tar.gz" -C "$out" "$name"
  echo "$out/$name.tar.gz"
fi
if [[ $system == linux-* ]]; then
  cargo deb -p "$app" --no-build --target "$target" --deb-version "$version-1" --output "$out/" >&2
  ls "$out"/*.deb
fi
