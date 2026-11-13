#!/usr/bin/env bash
set -euo pipefail
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_dir"
: "${ANDROID_JAR:?Set ANDROID_JAR}"
: "${D8_JAR:?Set D8_JAR}"
bash scripts/prepare-google-location-deps.sh
build_dir="${DF_GOOGLE_BUILD_DIR:-$repo_dir/artifacts/google-build}"
mkdir -p "$build_dir/classes" "$build_dir/dex" artifacts/generated/google-adapter
classpath="$ANDROID_JAR"
libraries=()
for jar in .tools/google-location/play-services-{location-21.4.0,tasks-18.4.1,basement-18.12.0,base-18.11.1}/classes.jar; do
  classpath="$classpath:$jar"
  libraries+=(--classpath "$jar")
done
find runtime/adapters/google -name '*.java' -print > "$build_dir/sources.txt"
javac --release 17 -encoding UTF-8 -cp "$classpath" -d "$build_dir/classes" @"$build_dir/sources.txt"
jar --create --file "$build_dir/adapter.jar" -C "$build_dir/classes" .
java -cp "$D8_JAR" com.android.tools.r8.D8 --release --min-api 31 \
  --lib "$ANDROID_JAR" "${libraries[@]}" --output "$build_dir/dex" "$build_dir/adapter.jar"
python3 scripts/embed-google-adapter.py "$build_dir/dex/classes.dex" artifacts/generated/google-adapter/GoogleAdapterDex.java
