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

## 发布

源码提交应排除 `output/`、`artifacts/`、`target/`、`node_modules/`、生成的 WebUI、二进制、日志、设备配置和过期过程说明。产品 ZIP 与 SHA256 只作为 GitHub Release 附件。

dev06 Release 保留已经安装并验证的原始 ZIP，其内部构建标识仍为开发时的 `4bff1ab-dirty`。发布标签对应整理后的源码；发布整理补充不依赖预编译文件的目录创建、CI 测试前安装依赖和当前文档，不更改运行期代码。重新编译的包应单独校验，不冒充同一份真机验收产物。
