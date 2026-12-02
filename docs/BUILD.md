# 构建与测试

使用 Linux 或 WSL，准备 Rust 工具链（含 `aarch64-linux-android` target）、JDK 21、CMake 3.28+、Ninja、主机 C/C++ 编译器、Python 3.11+、Node/npm、Android NDK r30 和 Android SDK。推荐官方 Node 26；CI 与前端测试使用 Node 26。WebUI 生产构建也已在 Node 22.22.1 上验证，但部分发行版的 Node 未编入 TypeScript 支持，不能直接运行下面的 `.ts` 测试。

```sh
git clone https://github.com/liligit1815/device_faker.git
cd device_faker
export ANDROID_NDK_HOME=/path/to/android-ndk-r30
export ANDROID_JAR=/path/to/android-sdk/platforms/android-36/android.jar
export D8_JAR=/path/to/android-sdk/build-tools/36.0.0/lib/d8.jar
bash scripts/prepare-runtime-deps.sh
export DF_LIBCXX_ROOT="$PWD/.tools/runtime/libcxx-r30"
cargo run --locked --package xtask -- build -r
```

输出为 `output/device_faker_ext-(release).zip` 和对应 `.sha256`。构建入口会生成 Rust/Native/DEX/WebUI，保留依赖许可，并验证完整包、空默认配置和 ARM64 ELF 对齐；不需要源码树预置 `.so`。准备脚本只拉取产品所需的固定版本子模块，不递归拉取第三方的文档与测试工程；下载依赖核验固定校验值。

可用 `CARGO_TARGET_DIR`、`DF_NATIVE_BUILD_DIR`、`DF_DEX_BUILD_DIR` 等变量指定本地缓存目录。不要提交缓存或将本地绝对路径写入构建配置。

## 检查

```sh
cargo fmt --all --check
bash scripts/test-host.sh
cargo clippy --locked -p device-faker-host-tests -p xtask --all-targets -- -D warnings
bash scripts/test-native-host.sh
cd webui
npm ci
node --test tests/*.test.ts tests/*.test.cjs
npm run lint
npm run type-check
npm run build
cd ..
python3 scripts/test_package_integrity.py 'output/device_faker_ext-(release).zip'
```

宿主权限测试需要 root 或无交互 sudo。普通 Android 应用注入必须另外在设备上验证；宿主测试与 Hook 注册计数不能替代手机读取值验收。

## 模板转换工具

WebUI 在本地解析 ZIP 和属性文本。开发时也可使用独立的 Rust 工具转换样本，在仓库根目录运行 `cargo run --locked --manifest-path device_faker_cli/Cargo.toml -- --help` 查看子命令。
