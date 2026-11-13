#!/usr/bin/env bash
set -euo pipefail
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_dir"
: "${ANDROID_JAR:?Set ANDROID_JAR}"
: "${D8_JAR:?Set D8_JAR}"
bash scripts/prepare-google-location-deps.sh --probe
build_dir="${DF_GOOGLE_BUILD_DIR:-$repo_dir/artifacts/google-build}/probe"
mkdir -p "$build_dir/classes" "$build_dir/dex" artifacts/probe
classpath="$ANDROID_JAR"
libraries=()
for jar in .tools/google-location/play-services-{location-21.4.0,tasks-18.4.1,basement-18.12.0,base-18.11.1}/classes.jar; do
  classpath="$classpath:$jar"
  libraries+=("$jar")
done
libraries+=(.tools/google-location/androidx-core-1.10.0.jar .tools/google-location/androidx-collection-1.0.0.jar)
find runtime/tests/google -name '*.java' -print > "$build_dir/sources.txt"
javac --release 17 -encoding UTF-8 -cp "$classpath" -d "$build_dir/classes" @"$build_dir/sources.txt"
jar --create --file "$build_dir/probe.jar" -C "$build_dir/classes" .
java -cp "$D8_JAR" com.android.tools.r8.D8 --release --min-api 31 \
  --lib "$ANDROID_JAR" --output "$build_dir/dex" "$build_dir/probe.jar" "${libraries[@]}"
cp "$build_dir/dex/classes.dex" artifacts/probe/google-sdk-probe.dex
