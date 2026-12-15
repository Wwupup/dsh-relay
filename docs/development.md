# 构建与测试

[文档首页](README.md) · [Windows / Linux 安装](hosts.md) · [移动端](../mobile/README.md)

## 构建电脑端与网关

使用稳定版 Rust（验证环境 1.95、edition 2021）、Cargo.lock 和目标平台的 C 工具链。Windows 原生构建需要 MSVC Build Tools 和 Windows SDK。以下命令在仓库根目录运行：

```sh
cargo fmt --all --check
cargo check --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --locked --release -p relay-agent
# 在 Linux 构建网关：
cargo build --locked --release -p relay-server
```

原生产物位于 `target/release`，显式指定 `--target` 时位于 `target/<triple>/release`。运行时不需安装 Rust、OpenSSL 或云端 Node 服务。使用预编译产物时确认系统架构、校验值和来源。

### Linux 静态与交叉编译

```bash
# Linux x86_64，先安装 musl-tools
rustup target add x86_64-unknown-linux-musl
CC_x86_64_unknown_linux_musl=musl-gcc cargo build --locked --release --workspace --target x86_64-unknown-linux-musl

# 已安装 Zig 的主机，交叉编译至 ARM64 Linux
cargo install --locked cargo-zigbuild
rustup target add aarch64-unknown-linux-musl
cargo zigbuild --locked --release --workspace --target aarch64-unknown-linux-musl

# Linux / WSL 安装 MinGW-w64 后构建 Windows x64 Agent
rustup target add x86_64-pc-windows-gnu
cargo build --locked --release -p relay-agent --target x86_64-pc-windows-gnu
```

Windows 原生构建可在 PowerShell 里指定静态 CRT：

```powershell
$env:RUSTFLAGS='-C target-feature=+crt-static'
cargo build --locked --release -p relay-agent --target x86_64-pc-windows-msvc
```

## 验证安装器

执行与当前系统匹配的一条。仅使用临时用户目录、随机测试令牌和模拟 profile，不启动服务或连接真实网关。

```sh
node desktop/tests/install.mjs target/release/relay-agent.exe
node desktop/tests/install.mjs target/release/relay-agent
```

覆盖无效配置拒绝、重复安装、保留其他插件、拒绝覆盖不一致配置、端口发布和销毁、注销与 Web 模式。Linux 的 Rust 测试还验证无效端口、用户不匹配、通道退出和失效文件。

## 在 WSL 验证真实 DSH Web

先在 WSL 中确认 `dsh --version`、`node --version`、`cargo --version` 可用。工作目录在 `/mnt/` 时，建议把 Cargo 缓存放在 Linux 文件系统。

```bash
export CARGO_TARGET_DIR="$HOME/.cache/dsh-relay-build"
python3 scripts/test-linux.py
```

该脚本以临时 HOME、DSH_HOME 和工作区启动仅监听回环的 `dsh web`，不打开浏览器、不显示登录链接。测试在本机运行 Rust 网关和真实 Agent 转发逻辑，经 WS/Yamux 比较直连与中继的根页面状态、类型和响应体。临时 Host 随脚本退出，测试不触碰用户会话或云端配置。

**结果判读**：`DSH HTML via WS/Yamux` 表示 HTML 页面透传成功；`Legacy Web` 只表示正确转发了旧版的认证拒绝，不是登录成功。这里不测公网证书、原生图形桌面、systemd 自启或真实对话。

## 自动化 UI 与真机验收

在 Linux / WSL 按 [移动端构建说明](../mobile/README.md) 生成本地资源，无需公网 IP。自动化浏览器测试使用回环服务与模拟账号，不使用该地址发起公网连接。

```bash
python3 mobile/prepare.py
(cd mobile/src-tauri && cargo test --locked -p relay-mobile-core)
npm ci --prefix mobile
npm ci --prefix desktop/tests
(cd mobile && npx playwright install chromium)
node desktop/tests/pairing.cjs
node desktop/tests/remote.cjs
DSH_TOUCH_TEST=1 cargo test -p relay-server --locked mobile_browser -- --ignored --nocapture
```

测试覆盖首次网关确认、取消后重扫、地址不一致拒绝、冷启动、设备登录、票据、撤销、跨设备 Cookie 分区、HTTP/SSE/WS、远程目录选择和停止请求。需要刷新说明图时在最后一条命令前加 `CAPTURE_UI=1`，只用测试数据生成到 `docs/images/`。

**真机另验**：首次扫码和 DSH 授权 → 看板返回 → 强制结束后冷启动 → 选择临时工作区 → 在空白测试会话中生成并停止 → Wi-Fi/蜂窝切换 → 退出 DSH 再启动 → 系统重新登录。未经本人允许不要在真实会话里发送或停止任务。
