#!/usr/bin/env bash
set -euo pipefail
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_dir"
: "${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME to Android NDK r30}"
ndk_bin="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ndk_bin/aarch64-linux-android31-clang"
export CC_aarch64_linux_android="$ndk_bin/aarch64-linux-android31-clang"
export AR_aarch64_linux_android="$ndk_bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --locked --release --target aarch64-linux-android -p device_faker --example session_probe --example foreground_probe
mkdir -p artifacts/probe
cp "${CARGO_TARGET_DIR:-target}/aarch64-linux-android/release/examples/session_probe" artifacts/probe/session_probe
cp "${CARGO_TARGET_DIR:-target}/aarch64-linux-android/release/examples/foreground_probe" artifacts/probe/foreground_probe
