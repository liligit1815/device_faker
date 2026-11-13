#!/usr/bin/env bash
set -euo pipefail
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_dir"
: "${DF_NATIVE_BUILD_DIR:?Build the runtime first and set DF_NATIVE_BUILD_DIR}"
: "${ANDROID_JAR:?Set ANDROID_JAR}"
: "${D8_JAR:?Set D8_JAR}"
bash scripts/build-google-adapter.sh
cmake -S runtime/native -B "$DF_NATIVE_BUILD_DIR" -DDF_BUILD_PROBE=ON
cmake --build "$DF_NATIVE_BUILD_DIR" --target df_runtime_probe --parallel "${DF_BUILD_JOBS:-4}"
build_dir="${DF_PROBE_BUILD_DIR:-$repo_dir/artifacts/probe-build}"
mkdir -p "$build_dir/classes" "$build_dir/dex" "$build_dir/host-dex" artifacts/probe
find runtime/java runtime/tests/java -name '*.java' -print > "$build_dir/sources.txt"
printf '%s\n' artifacts/generated/google-adapter/GoogleAdapterDex.java >> "$build_dir/sources.txt"
javac --release 17 -encoding UTF-8 -cp "$ANDROID_JAR" -d "$build_dir/classes" @"$build_dir/sources.txt"
jar --create --file "$build_dir/probe.jar" -C "$build_dir/classes" .
java -cp "$D8_JAR" com.android.tools.r8.D8 --release --min-api 31 \
  --lib "$ANDROID_JAR" --output "$build_dir/dex" "$build_dir/probe.jar"
cp "$build_dir/dex/classes.dex" artifacts/probe/probe.dex
# Keep the process classpath free of runtime classes. Otherwise parent-first
# delegation would bypass InMemoryDexClassLoader and conceal loader failures.
jar --create --file "$build_dir/host.jar" -C "$build_dir/classes" \
  io/github/liligit1815/devicefaker/runtime/StandaloneProbe.class
java -cp "$D8_JAR" com.android.tools.r8.D8 --release --min-api 31 \
  --lib "$ANDROID_JAR" --output "$build_dir/host-dex" "$build_dir/host.jar"
cp "$build_dir/host-dex/classes.dex" artifacts/probe/host.dex
cp "$DF_NATIVE_BUILD_DIR/libdf_runtime_probe.so" artifacts/probe/
cp runtime/tests/profile.json artifacts/probe/profile.json
python3 - <<'PY'
import json
from pathlib import Path
base = json.loads(Path('runtime/tests/profile.json').read_text())
for mode in ('full', 'names', 'cores', 'none'):
    profile = dict(base)
    profile.pop('cpu_cores', None)
    if mode in ('full', 'cores'): profile['cpu_cores'] = 3
    if mode in ('full', 'names'):
        profile.update(cpu_name='DF Test CPU 中文', cpu_hardware='DF Test SoC')
    Path(f'artifacts/probe/cpu-{mode}.json').write_text(json.dumps(profile, ensure_ascii=False), encoding='utf-8')
for mode in ('full', 'coordinates'):
    profile = dict(base, latitude=31.25, longitude=121.5)
    if mode == 'full': profile.update(altitude=123.5, accuracy=8.5)
    Path(f'artifacts/probe/location-{mode}.json').write_text(json.dumps(profile, ensure_ascii=False), encoding='utf-8')
for mode in ('full', 'mac', 'ipv4', 'none'):
    profile = dict(base)
    for key in ('wifi_ssid', 'wifi_mac', 'wifi_bssid', 'local_ipv4'): profile.pop(key, None)
    if mode != 'none': profile.update(wifi_ssid='测试网络', wifi_bssid='02:66:77:88:99:aa')
    if mode in ('full', 'mac'): profile['wifi_mac'] = '02:11:22:33:44:55'
    if mode in ('full', 'ipv4'): profile['local_ipv4'] = '192.168.2.5'
    Path(f'artifacts/probe/network-{mode}.json').write_text(json.dumps(profile, ensure_ascii=False), encoding='utf-8')
PY
cp runtime/tests/gpu-profile.json artifacts/probe/gpu-filter.json
sed '/"gpu_version":/d; /"gpu_extensions":/d; s/"gpu_capability_mode": "filter"/"gpu_capability_mode": "preserve"/' \
  runtime/tests/gpu-profile.json > artifacts/probe/gpu-preserve.json
sed 's/"gpu_capability_mode": "filter"/"gpu_capability_mode": "experimental"/' \
  runtime/tests/gpu-profile.json > artifacts/probe/gpu-experimental.json
