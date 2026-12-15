# DSH Relay 移动端

[快速部署](../docs/quickstart.md) · [鸿蒙](harmony/README.md)。Android ARM64，最低 API 26。安装 `dist/DSH-Relay-android-arm64.apk`，同签名覆盖安装请保留数据。首次使用在电脑上执行 `node scripts/relay.mjs pair` 或双击 `scripts/windows/pair.cmd`。已授权时不需要账号密码。

两端均使用本地 `web/` 资源。`https://tauri.localhost/` 是 App 内部来源，不通过公网解析。App 使用独立密钥登录 `/_relay/v3/`，凭据不写 URL，不给 DSH 页面提供设备签名接口。Android 通用包要求支持 WebMessageListener 的系统 WebView，使用 Keystore（固定包在旧 WebView 上可退回 WebCrypto），鸿蒙使用 WebCrypto + IndexedDB。卸载或清除数据可能需要重新绑定。扫码使用随包的 jsQR，许可证在 `web/jsqr/LICENSE`。

## 通用包与固定包

**干净检出默认生成通用包**。直接运行下面的构建脚本即可。首次扫新版网关二维码时核对公网 IPv4；旧二维码和 10 位手动码需要另填地址。确认前不会联系网关。只记住一台网关，该网关下可有多台电脑。退出登录不会解除绑定。换网关请按 [迁移指南](../docs/operations.md) 操作。

自用固定包可先执行 `python3 mobile/prepare.py --gateway 203.0.113.10`（替换为自己的地址）。后续构建沿用该设置，**请勿分发固定包**。运行 `python3 mobile/prepare.py --universal` 可清除本检出的固定地址设置；Windows 可用 `python`。本机 `mobile/gateway.txt`、`web/gateway.js` 和 `src-tauri/tauri.conf.json` 不进 Git，构建配置修改请编辑 `src-tauri/tauri.conf.template.json`。没有实际地址时不会默认连接任何服务器。

## 一键构建

在仓库根目录的 Windows PowerShell 运行（本机使用已配置的 WSL 工具链，无需启动 Android Studio）：

```powershell
wsl -e bash mobile/build-android.sh
Get-FileHash .\dist\DSH-Relay-android-arm64.apk -Algorithm SHA256
```

Linux / WSL 下可直接执行 `bash mobile/build-android.sh`。本机验证环境：JDK 21、Node 24、Rust stable + `rustup target add aarch64-linux-android`、`$HOME/android-sdk`、SDK Platform 37、Build Tools 37.0.0、NDK 27.0.12077973。可覆盖 `ANDROID_HOME`、`NDK_HOME`、`BUILD_TOOLS_VERSION`。Android 工程已保存在 `src-tauri/gen/android`，不要重新 `tauri android init` 覆盖配置。换环境或更新 npm 锁文件时先在 `mobile` 下执行 `npm ci`。

脚本构建 release APK，检查 ZIP 对齐，个人预览签名并验证，生成相邻 `.sha256`。**不会自动安装。** 首次生成专用密钥及随机密码文件，保存在 WSL 的 `${XDG_DATA_HOME:-$HOME/.local/share}/dsh-relay/preview/`，不在项目内。仅用于个人测试，请私下保护并备份；换签名不能直接覆盖安装。不要把该目录放入源码仓库或传给别人。


### 签名通用 APK

`bash mobile/build-android.sh --unsigned` 与 CI 一样跳过个人签名。下载未签名包后先核对 `SHA256SUMS`。已有 Android SDK 和个人发布密钥时可在 Build Tools 目录加入 PATH 后执行（密码通过交互提示输入）：

```sh
apksigner sign --ks /path/to/your.keystore --out DSH-Relay.apk DSH-Relay-android-arm64-unsigned.apk
apksigner verify --verbose --print-certs DSH-Relay.apk
```

没有密钥时，建议用上面的本地构建脚本自动生成个人签名。不要使用他人提供的密钥。鸿蒙需按 [DevEco 指南](harmony/README.md) 本地构建和签名。

## 测试

构建脚本需要 Python 3。构建时 `prepare.py` 同步移动端资源和 CSP；勿手改生成的 `web/gateway.js`。测试在 WSL 的工程根目录执行：

```bash
python3 mobile/prepare.py
(cd mobile/src-tauri && cargo test --locked -p relay-mobile-core)
npm ci --prefix mobile
npm ci --prefix desktop/tests
(cd mobile && npx playwright install chromium)
DSH_TOUCH_TEST=1 cargo test -p relay-server --locked mobile_browser -- --ignored --nocapture
```

浏览器测试仅使用模拟账号、本地回环网关和 Agent。可额外设置 `DSH_LOGIN_FIXTURE` 为临时目录的绝对路径，包含 DSH 未登录的静态 `index.html` 与配对组件 `client.js`。不要使用含个人凭据的页面。
