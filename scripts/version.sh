#!/usr/bin/env bash
# Печатает версию этой сборки, для scripts/package.sh.
# На теге vX.Y.Z – X.Y.Z, и она обязана совпасть с версией в Cargo.toml. Иначе версия из Cargo.toml с ~git,
# временем коммита и самим коммитом: для Debian это раньше релиза, к которому сборка ведёт.
#
#   scripts/version.sh        → 0.2.0~git20261231090000.7ea0269
set -euo pipefail
cd "$(dirname "$0")/.."

id=$(cargo pkgid -p asteroid-harvest)
crate=${id##*[#@]}
if [[ ${GITHUB_REF_TYPE:-} == tag ]]; then
  tag=$GITHUB_REF_NAME
else
  tag=$(git tag --points-at HEAD --list 'v*' | head -1)
fi
if [[ -n $tag ]]; then
  [[ $tag == "v$crate" ]] || {
    echo "тег $tag не совпадает с версией $crate в Cargo.toml" >&2
    exit 1
  }
  echo "$crate"
else
  when=$(TZ=UTC git log -1 --format=%cd --date=format-local:%Y%m%d%H%M%S)
  echo "$crate~git$when.$(git rev-parse --short=7 HEAD)"
fi
