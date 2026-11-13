#!/usr/bin/env bash
set -euo pipefail
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_dir"
sdk="${1:?Pass SDK directory}"
mode="${2:-compile}"
out=artifacts/runtime-app-probe
if [[ "$mode" == compile ]]; then
  : "${ANDROID_NDK_HOME:?Set Android NDK path}"
  mkdir -p "$out/classes" "$out/dex" "$out/lib/arm64-v8a"
  javac --release 17 -encoding UTF-8 -cp "$sdk/platforms/android-36/android.jar" -d "$out/classes" runtime/tests/runtime-app/MainActivity.java
  jar --create --file "$out/app.jar" -C "$out/classes" .
  java -cp "$sdk/build-tools/36.0.0/lib/d8.jar" com.android.tools.r8.D8 --release --min-api 31 --lib "$sdk/platforms/android-36/android.jar" --output "$out/dex" "$out/app.jar"
  "$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android31-clang" \
    -std=c17 -Wall -Wextra -Werror -fPIC -shared -Wl,-z,max-page-size=16384 \
    runtime/tests/runtime-app/harness.c -llog -ldl -o "$out/lib/arm64-v8a/libdf_app_harness.so"
  cp artifacts/runtime/arm64-v8a/libdf_runtime.so "$out/lib/arm64-v8a/"
  if ! test -f "$out/test-only.p12"; then
    keytool -genkeypair -keystore "$out/test-only.p12" -storepass android -keypass android -alias device-faker-runtime-probe \
      -keyalg RSA -keysize 2048 -validity 3650 -dname 'CN=Device Faker Runtime Development Probe'
  fi
elif [[ "$mode" == sign ]]; then
  java -jar "$sdk/build-tools/36.0.0/lib/apksigner.jar" sign --ks "$out/test-only.p12" --ks-pass pass:android --key-pass pass:android \
    --out "$out/device-faker-runtime-probe.apk" "$out/aligned.apk"
  java -jar "$sdk/build-tools/36.0.0/lib/apksigner.jar" verify --verbose "$out/device-faker-runtime-probe.apk"
else
  printf 'Unknown mode: %s\n' "$mode" >&2; exit 1
fi
