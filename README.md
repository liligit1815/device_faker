# Device Faker Ext

Device Faker Ext 是面向 ARM64、Android 12（API 31）及以上系统的 KernelSU 模块。它通过独立的 Zygisk 实现，让选定的应用读取自定义设备信息。可用字段取决于应用调用的接口、权限和系统服务。

## 功能

- **设备与硬件**　配置机型、品牌、系统属性、CPU 型号与核数，以及 GPU 厂商、渲染器、版本与扩展列表。
- **标识与 SIM**　配置 Android ID、GSF ID、IMEI、MEID、IMSI、手机号和订阅信息。支持的读取接口及服务依赖见[兼容性说明](docs/COMPATIBILITY.md)。
- **网络与位置**　设置应用可见的网络类型、Wi-Fi 名称、BSSID、MAC、本地 IPv4 和经纬度。
- **模板与应用绑定**　在 WebUI 中创建、导入或复用模板，也可单独配置某个应用。绑定按 Android 用户、UID 和应用签名区分，同一应用的主用户和分身可以使用不同配置。
- **保存与诊断**　保存前校验字段并检查外部修改，通过后原子替换配置并保留上一版。诊断页显示目标进程使用的配置版本和绑定状态。[配置说明](docs/CONFIG.md)

## 开发

Rust 模块与配置管理位于 `src/`，Native 和 Java 运行层位于 `runtime/`，Vue/TypeScript 管理界面位于 `webui/`。宿主测试位于 `host-tests/`。Linux 或 WSL 环境准备好依赖后，在仓库根目录运行 `cargo run --locked --package xtask -- build -r` 构建完整模块。[构建与测试](docs/BUILD.md)

项目基于 [Seyud/device_faker](https://github.com/Seyud/device_faker)，采用 GPL-3.0-or-later。运行层使用 LSPlant、Dobby 和 xDL。[许可证](LICENSE) · [上游版权声明](NOTICES) · [第三方依赖与许可](runtime/THIRD_PARTY.txt)
