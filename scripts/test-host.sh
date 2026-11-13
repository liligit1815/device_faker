#!/usr/bin/env bash
set -euo pipefail
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_dir"
if [[ "$(id -u)" == 0 ]]; then
  cargo test --locked -p device-faker-host-tests
else
  # Compile as the caller, but run credential/ownership tests with their real
  # root requirement instead of silently skipping them on an ordinary CI user.
  command -v sudo >/dev/null || { printf 'Root or passwordless sudo is required for credential tests\n' >&2; exit 1; }
  host="$(rustc -vV | sed -n 's/^host: //p')"
  runner="CARGO_TARGET_${host^^}_RUNNER"
  runner="${runner//-/_}"
  env "$runner=sudo -n --preserve-env=JAVA_HOME" cargo test --locked -p device-faker-host-tests
fi
