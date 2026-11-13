#!/usr/bin/env bash
set -euo pipefail
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_dir"
: "${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to Android NDK r30}"
ndk_bin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
test -x "$ndk_bin/aarch64-linux-android31-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ndk_bin/aarch64-linux-android31-clang"
export CC_aarch64_linux_android="$ndk_bin/aarch64-linux-android31-clang"
export AR_aarch64_linux_android="$ndk_bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
profile="${DF_BUILD_PROFILE:-release}"
args=()
case "$profile" in
  release) args+=(--release) ;;
  debug) ;;
  *) printf 'Unsupported DF_BUILD_PROFILE: %s\n' "$profile" >&2; exit 1 ;;
esac
cargo build --locked "${args[@]}" --target aarch64-linux-android -p device_faker
mkdir -p artifacts/native
cp "${CARGO_TARGET_DIR:-target}/aarch64-linux-android/$profile/libzygisk.so" artifacts/native/arm64-v8a.so
cp "${CARGO_TARGET_DIR:-target}/aarch64-linux-android/$profile/df_guardian" artifacts/native/df_guardian
"$ndk_bin/llvm-readelf" -h -l artifacts/native/arm64-v8a.so
