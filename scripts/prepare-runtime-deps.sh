#!/usr/bin/env bash
set -euo pipefail
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_dir"
git submodule update --init third_party/lsplant third_party/dobby third_party/xdl
git -C third_party/lsplant submodule update --init lsplant/src/main/jni/external/dex_builder
git -C third_party/lsplant/lsplant/src/main/jni/external/dex_builder submodule update --init external/parallel_hashmap
deps_dir="${DF_DEPS_DIR:-$repo_dir/.tools/runtime}"
mkdir -p "$deps_dir"
version=30.0.16248370
aar="$deps_dir/libcxx-$version.aar"
sha256=8bb6839964cdd5b814255c2674a9bb4a7ba5a6b2e15284c307694a571e8d5f7c
if ! test -f "$aar"; then
  curl --fail --location --retry 3 \
    "https://repo.maven.apache.org/maven2/org/lsposed/libcxx/libcxx/$version/libcxx-$version.aar" -o "$aar.part"
  printf '%s  %s\n' "$sha256" "$aar.part" | sha256sum --check
  mv "$aar.part" "$aar"
fi
printf '%s  %s\n' "$sha256" "$aar" | sha256sum --check
mkdir -p "$deps_dir/libcxx-r30"
unzip -q -o "$aar" -d "$deps_dir/libcxx-r30"
printf 'DF_LIBCXX_ROOT=%s\n' "$deps_dir/libcxx-r30"
