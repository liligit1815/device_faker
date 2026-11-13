# Device Faker Ext

基于 [Seyud/device_faker](https://github.com/Seyud/device_faker) 的 KernelSU + 独立 Zygisk 扩展版本。通过应用安装身份绑定，为选定应用提供设备信息视图；不要求安装 LSPosed 框架。运行层使用 LSPlant、Dobby 和 xDL，许可与固定版本见 [第三方说明](runtime/THIRD_PARTY.txt)。

当前版本：**v0.1.0-dev06，开发预发布版**。[下载安装包](https://github.com/liligit1815/device_faker/releases)；ZIP 是 KernelSU 模块，不是 APK。

## 功能

- 模板和逐应用配置，中文界面、可搜索选项与自定义输入。
- Build/系统属性、CPU 描述和核数、GPU 厂商/渲染器/版本/扩展。
- IMEI、MEID、IMSI、手机号、SIM/订阅信息、Android ID、Device ID、GSF ID。
- 网络类型、Wi-Fi SSID/BSSID/MAC、本地 IPv4、位置和经纬度视图。
- 按 Android 用户、UID 和应用签名绑定；分身单独选择与保存。
- 配置校验、原子保存、失败回滚、重名保护和外部修改冲突检测。
- 当前开机/配置版本/进程诊断，主页统计自动刷新，快速切页手势归位。

这些是已实现的配置与拦截范围，不表示每个 API、应用或 ROM 都会返回伪装值。UDID 暂未实现；接口、服务与权限边界见 [兼容性说明](docs/COMPATIBILITY.md)。

## 使用

1. 在支持的 ARM64 设备上准备 KernelSU 和独立 Zygisk 实现。本包最低 API 31，已验证设备为 NX809J / Android 17；其他设备需要单独验证。
2. 从本仓库 Release 下载 ZIP，在 KernelSU 中安装并重启。升级安装保留现有配置。
3. 打开模块 WebUI，建立模板并选择应用后保存。默认配置不选择任何应用。
4. 强行停止目标应用的全部进程，再重新打开；仅关闭界面可能仍留下旧配置进程。

配置目录：`/data/adb/device_faker_ext/config/`。不要套用上游旧版 `/data/adb/device_faker/` 的路径或分身回退规则。详见 [配置说明](docs/CONFIG.md)。

## 开发

[构建与测试](docs/BUILD.md)提供 Linux/WSL 完整构建入口。仓库只保留源码、测试源码、必要配置和当前文档；安装包及校验文件仅放在 Release。运行日志、设备数据、开发过程报告、缓存、编译产物和本地密钥不提交。

`device_faker_cli/` 是可选的开发转换工具，不随模块打包；运行期的模板导入由 WebUI 完成。`examples/upstream-defaults.toml` 仅为上游配置参考，不能绕过当前安装身份绑定。

项目采用 [GPL-3.0-or-later](LICENSE)，保留 [上游版权声明](NOTICES)和依赖许可。
