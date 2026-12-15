# DSH Relay · HarmonyOS（Mate 60 Pro / ARM64）

这是 Stage 模型 HAP，不是 Android APK。DevEco Studio 26.0.1.450 随附 SDK 26.0.1.130，编译目标 API 26，最低 API 20。实际系统以设备为准。应用标识 `tech.wwupup.dshrelay`。

[快速部署](../../docs/quickstart.md) · [设备授权与使用](../../docs/usage.md)

## 首次安装

1. 在手机开启开发者选项与 USB 调试，连接、解锁并确认信任本机。全新检出默认生成通用包，不用填写 IP。已有本机固定配置请先看 [构建模式](../README.md)。
2. 使用 Windows PowerShell 7 执行下方构建脚本生成本地资源、原生库和工程配置，再用 DevEco Studio 打开 `mobile/harmony` 目录而非 `entry` 子目录。也可以双击 `scripts/windows/open-harmony.cmd`，非默认安装目录先设置 `DEVECO_HOME`。
3. 在 **File → Project Structure → Project → Signing Configs** 选择 `default`，启用自动签名（Automatically generate signature），按提示登录有调试权限的华为开发者账号、选择设备并应用。不要把密码、验证码或签名文件发给他人。如果提示包名已被占用，请先确认账号下的应用归属。
4. 选择真机及 `entry`，点击 **Run ▶** 编译、签名并安装调试版。首次安装可按系统提示授权调试安装。`dist` 中的 `unsigned.hap` 是无签名构建产物，不能直接点开安装；个人调试签名有有效期，不是永久分发证书。
5. 电脑运行 `node scripts/relay.mjs pair`，手机打开 DSH Relay 并点「扫码配对」，首次核对网关 IP。只有扫码时才请求相机权限；拒绝可用手动码。手机名使用系统机型名，不需要输入备注。首次进入 DSH 若提示批准，在电脑「设置 → 手机连接」核对请求。旧 Android 设备的密钥不会迁移，新设备只需独立绑定一次。

## 重建与检查

设置 `DEVECO_HOME` 为 DevEco Studio 安装目录，或通过 `-Studio` 传入。也可以将安装目录单独一行写入不受 Git 跟踪的 `mobile/deveco.local.txt`。在仓库根目录下使用 PowerShell 7，本机需要 WSL 中的 Rust、`aarch64-unknown-linux-ohos` 目标和 Windows 版 DevEco Studio。构建脚本默认向 `dist` 导出无签名包与 SHA-256；指定 `-Signed` 时会校验签名后导出签名包。不自动安装、不生成调试证书。

```powershell
.\mobile\build-harmony.ps1
# 已完成 IDE 自动签名并选择正确的 product 签名配置后：
.\mobile\build-harmony.ps1 -Mode debug -Signed
& "$env:DEVECO_HOME\sdk\default\openharmony\toolchains\hdc.exe" list targets
```

支持 `-Mode debug` 和 `-Studio <DevEcoStudio目录>`。首次检出需先构建以生成 `entry/libs/arm64-v8a/librelay.so` 与本地 `build-profile.json5`。后续修改 Rust 或 C 后重跑脚本，纯 ArkTS 可直接在 IDE 中 Run。新版 IDE 会将材料放入 `.sign/sign-config.json5`，`build-profile.json5` 中 `default` 产品的 `signingConfig` 需引用对应配置名。已签名调试包包含设备授权信息，仅供个人使用。签名配置、密钥、证书与 IDE 缓存均不进版本库；维护可公开的构建配置时修改 `build-profile.template.json5`，本机已有配置不会被覆盖。

## 共享与安全

- 本地资源由 `mobile/prepare.py --harmony` 打包，ArkWeb 从 rawfile 提供 `https://tauri.localhost/`。真实远端仅允许共享 Rust 白名单的公网 IP 和设备端口。不向 DSH 页面开放本机密钥桥，TLS 错误不放行。升级前请查看 [迁移说明](../../docs/operations.md)。首次用 IDE 运行之前须先运行构建脚本来生成本地资源与原生库。
- ArkWeb 复用线上扫码、工作区、SSE 和 WebSocket。仅为精确看板主页面设置机型显示名，仅向看板授权视频，拒绝音频、位置与本地文件访问。配对使用 WebCrypto 不可导出 P-256 私钥和应用内 IndexedDB，不承诺硬件级密钥保护。卸载或清除应用数据后需重新配对。撤销授权用 `node scripts/relay.mjs manage`。
- `mobile/tests/browser.cjs` 用 Playwright、临时网关与测试 Agent 测试共用页面和认证流程。真正需要实机验收的是 ArkWeb 摄像头、应用重启后密钥保留、键盘避让、返回手势、工作区切换、生成与停止。请用临时会话测试，不操作已有任务。
