#!/usr/bin/env bash
set -euo pipefail
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_dir"
: "${ANDROID_JAR:?Set ANDROID_JAR}"
: "${D8_JAR:?Set D8_JAR}"
build_dir="${DF_IDENTITY_BUILD_DIR:-$repo_dir/artifacts/identity-build}"
mkdir -p "$build_dir/classes" "$build_dir/dex" artifacts/identity
find identity/java -name '*.java' -print > "$build_dir/sources.txt"
javac --release 17 -encoding UTF-8 -cp "$ANDROID_JAR" -d "$build_dir/classes" @"$build_dir/sources.txt"
jar --create --file "$build_dir/identity.jar" -C "$build_dir/classes" .
java -cp "$D8_JAR" com.android.tools.r8.D8 --release --min-api 31 --lib "$ANDROID_JAR" --output "$build_dir/dex" "$build_dir/identity.jar"
cp "$build_dir/dex/classes.dex" artifacts/identity/identity.dex
