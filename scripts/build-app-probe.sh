#!/usr/bin/env bash
set -euo pipefail
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_dir"
sdk="${1:?Pass SDK directory}"
mode="${2:-compile}"
kind="${3:-app}"
[[ "$kind" == app || "$kind" == control ]] || { printf 'Invalid probe kind\n' >&2; exit 1; }
out=artifacts/app-probe
if [[ "$mode" == compile ]]; then
  mkdir -p "$out/classes" "$out/dex"
  javac --release 17 -encoding UTF-8 -cp "$sdk/platforms/android-36/android.jar" \
    -d "$out/classes" runtime/tests/app/*.java
  jar --create --file "$out/app.jar" -C "$out/classes" .
  java -cp "$sdk/build-tools/36.0.0/lib/d8.jar" com.android.tools.r8.D8 --release --min-api 31 \
    --lib "$sdk/platforms/android-36/android.jar" --output "$out/dex" "$out/app.jar"
  if ! test -f "$out/test-only.p12"; then
    keytool -genkeypair -keystore "$out/test-only.p12" -storepass android -keypass android \
      -alias device-faker-probe -keyalg RSA -keysize 2048 -validity 3650 -dname 'CN=Device Faker Development Probe'
  fi
elif [[ "$mode" == sign ]]; then
  java -jar "$sdk/build-tools/36.0.0/lib/apksigner.jar" sign --ks "$out/test-only.p12" \
    --ks-pass pass:android --key-pass pass:android --out "$out/device-faker-$kind-probe.apk" "$out/$kind-aligned.apk"
  java -jar "$sdk/build-tools/36.0.0/lib/apksigner.jar" verify --verbose "$out/device-faker-$kind-probe.apk"
else
  printf 'Unknown mode: %s\n' "$mode" >&2; exit 1
fi
