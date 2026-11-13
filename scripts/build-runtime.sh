#!/usr/bin/env bash
set -euo pipefail
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_dir"
: "${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to NDK r30}"
: "${DF_LIBCXX_ROOT:?Set DF_LIBCXX_ROOT to the verified libcxx AAR extraction}"
build_dir="${DF_NATIVE_BUILD_DIR:-$repo_dir/artifacts/runtime-build}"
cmake -S runtime/native -B "$build_dir" -G Ninja \
  -DCMAKE_TOOLCHAIN_FILE="$ANDROID_NDK_HOME/build/cmake/android.toolchain.cmake" \
  -DANDROID_ABI=arm64-v8a -DANDROID_PLATFORM=android-31 -DANDROID_STL=none \
  -DCMAKE_BUILD_TYPE="${DF_CMAKE_BUILD_TYPE:-Release}" -DDF_LIBCXX_ROOT="$DF_LIBCXX_ROOT"
cmake --build "$build_dir" --target df_runtime --parallel "${DF_BUILD_JOBS:-4}"
mkdir -p artifacts/runtime/arm64-v8a
cp "$build_dir/libdf_runtime.so" artifacts/runtime/arm64-v8a/
"$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-readelf" -d -l artifacts/runtime/arm64-v8a/libdf_runtime.so
