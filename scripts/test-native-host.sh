#!/usr/bin/env bash
set -euo pipefail
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$repo_dir"
mkdir -p artifacts/native-tests
g++ -std=c++23 -g -O1 -fno-omit-frame-pointer -fsanitize=address,undefined \
  runtime/native/elf_symbols.cpp runtime/native/tests/elf_symbols_test.cpp \
  -ldl -o artifacts/native-tests/elf_symbols_test
artifacts/native-tests/elf_symbols_test
g++ -std=c++23 -g -O1 -fno-omit-frame-pointer -fsanitize=address,undefined \
  runtime/native/gpu_profile.cpp runtime/native/tests/gpu_profile_test.cpp \
  -o artifacts/native-tests/gpu_profile_test
artifacts/native-tests/gpu_profile_test

g++ -std=c++23 -g -O1 -fno-omit-frame-pointer -fsanitize=address,undefined \
  runtime/native/cpu_profile.cpp runtime/native/cpu_file.cpp runtime/native/tests/cpu_profile_test.cpp \
  -pthread -o artifacts/native-tests/cpu_profile_test
artifacts/native-tests/cpu_profile_test

g++ -std=c++23 -g -O1 -fno-omit-frame-pointer -fsanitize=address,undefined \
  runtime/native/network_profile.cpp runtime/native/tests/network_profile_test.cpp \
  -o artifacts/native-tests/network_profile_test
artifacts/native-tests/network_profile_test
