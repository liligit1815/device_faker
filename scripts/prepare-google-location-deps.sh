#!/usr/bin/env bash
set -euo pipefail
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
directory="$repo_dir/.tools/google-location"
mkdir -p "$directory"
while read -r artifact version checksum; do
  archive="$directory/$artifact-$version.aar"
  if [[ ! -f "$archive" ]]; then
    curl --fail --location --retry 2 --max-time 90 \
      "https://dl.google.com/dl/android/maven2/com/google/android/gms/$artifact/$version/$artifact-$version.aar" -o "$archive.download"
    printf '%s  %s\n' "$checksum" "$archive.download" | sha256sum -c -
    mv -- "$archive.download" "$archive"
  fi
  printf '%s  %s\n' "$checksum" "$archive" | sha256sum -c -
  mkdir -p "$directory/$artifact-$version"
  unzip -o -q "$archive" classes.jar -d "$directory/$artifact-$version"
done <<'DEPENDENCIES'
play-services-location 21.4.0 d01c5cbb18c46309b1980535acd7b9d49062537a0c666ab2946c9aabc6b4dcbd
play-services-tasks 18.4.1 e8e3a012e50209f80ce2d988ad3b31927d20fee155d0b6538859bc0d903673d2
play-services-basement 18.12.0 30e9df7012c15ef31a4b288b3d77eb4550b195a0581675cad121b0b4bbc47b76
play-services-base 18.11.1 07f3a7cc24ecaed8b59b5f9ee909a7d7ced547984554ef31e84ac6efeb26b3ad
DEPENDENCIES

if [[ "${1:-}" == --probe ]]; then
  while read -r relative name checksum; do
    file="$directory/$name"
    if [[ ! -f "$file" ]]; then
      curl --fail --location --retry 2 --max-time 90 "https://dl.google.com/dl/android/maven2/$relative" -o "$file.download"
      printf '%s  %s\n' "$checksum" "$file.download" | sha256sum -c -
      mv -- "$file.download" "$file"
    fi
    printf '%s  %s\n' "$checksum" "$file" | sha256sum -c -
  done <<'PROBE_DEPENDENCIES'
androidx/core/core/1.10.0/core-1.10.0.aar androidx-core-1.10.0.aar 384f05dddec745390c0a0cc44c18292494759fdf1e07a28071a7095bb544c3f5
androidx/collection/collection/1.0.0/collection-1.0.0.jar androidx-collection-1.0.0.jar 9c8d117b5c2bc120a1cdfeb857e05b495b16c36013570372a708f7827e3ac9f9
PROBE_DEPENDENCIES
  unzip -p "$directory/androidx-core-1.10.0.aar" classes.jar > "$directory/androidx-core-1.10.0.jar"
fi
