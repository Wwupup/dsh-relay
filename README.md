# DSH Relay

[English](README.en.md) · [更新日志](CHANGELOG.md) · [贡献指南](CONTRIBUTING.md) · [CI](https://github.com/Wwupup/dsh-relay/actions/workflows/ci.yml)

> 非官方的自托管项目，与 DeepSeek 无隶属关系。仓库只提供中继、客户端和适配插件，不包含 DSH 本体或公共网关。

**用手机接着操作电脑上的 DeepSeek Harness。** 在外面查看任务进度、切换工作区、继续对话或停止生成。代码和正在运行的任务仍在原来的电脑上，手机打开的是同一台 DSH Host 的 Web 界面，不是远程桌面画面。

[快速部署](docs/quickstart.md) · [使用指南](docs/usage.md) · [平台与安装](docs/hosts.md) · [安全边界](docs/security.md) · [排障](docs/troubleshooting.md) · [全部文档](docs/README.md)

<p align="center">
  <img src="docs/images/login.png" width="235" alt="手机扫码配对">
  <img src="docs/images/board.png" width="235" alt="设备列表、连接和延迟">
  <img src="docs/images/board-dark.png" width="192" alt="窄屏深色模式">
</p>

> 图片来自隔离的浏览器测试，设备、指纹和延迟均为示例，不是公网性能承诺。

## 适合谁

适合有一台自管 Linux 服务器，希望从手机访问自己一台或多台电脑的 DSH 用户。电脑只需能向外建立 HTTPS 连接，不需要在办公或家庭网络开放入站端口，也不用给手机配置 VPN。

- **打开即用**：首次扫码绑定，必要时再完成 DSH 自身授权。以后用设备密钥登录；只配置了一台且在线时自动进入，多台时显示看板。
- **复用 DSH**：HTTP、SSE 和 WebSocket 共用同一条隧道。桌面插件补充手机授权、目录选择和触屏停止；没有单独复制会话数据库。
- **可控**：手机可停用某台电脑；电脑可撤销丢失手机的授权。两种操作都不会自动终止正在执行的任务。

**不适合**需要浏览器访客入口、iOS 客户端、多租户隔离、端到端加密或跨节点容灾的场景。服务器能接触转发的明文，必须由你信任。服务器或电脑离线时无法远程操作。

## 工作方式

```text
手机 App ── HTTPS ──▶ 自管 Linux 服务器 ◀── WSS / Yamux ── 电脑 Agent ──▶ 本机 DSH
  本地看板            Caddy → relay-server     每台电脑主动连接        127.0.0.1
```

一台固定 IPv4 网关即可。App 内置看板，不提供公网登录页。通用包首次扫码时核对并记住网关 IPv4，**不需要为每台服务器重新编译**。网关须有有效的 IP 证书。这不是 P2P。详见 [架构和连接生命周期](docs/architecture.md)。

## 平台

| 角色 | 支持路径 | 验证范围 |
| --- | --- | --- |
| 网关 | Linux + systemd + Caddy | Ubuntu x86_64 实际部署 |
| Windows 电脑 | Desktop 自动跟随 / 固定端口 Web | DSH Desktop 0.3.0 真机；新版安装器通过隔离测试 |
| Linux 电脑 | [固定端口 Web](docs/hosts.md) / Desktop 自动跟随 | WSL Ubuntu 已验证 DSH Web 0.3.0-rc.2 登录页转发；Desktop 仅隔离测试，未验收图形桌面与自启 |
| 手机 | Android ARM64 / HarmonyOS ARM64 | Honor V20、Mate 60 Pro（HarmonyOS 7）已验证固定地址版；通用版待真机复验 |

Desktop 模式依赖目标系统上已安装且兼容的 DSH 桌面发行版及 `desktop` profile。Relay 不包含 DSH 本体；没有兼容桌面插件环境时，使用已提供本机 Web 端口的 DSH。

## 从哪里开始

**全新部署**：先按 [快速部署](docs/quickstart.md) 配置网关、领取每台电脑独立的 `agent-ID.toml`，再构建或安装通用的 [Android](mobile/README.md) 或 [鸿蒙 App](mobile/harmony/README.md)。Git 不包含安装包、实际网关地址或私钥。

**已有网关，添加电脑**：准备好这台电脑的配置文件、Rust 工具链和 Node.js 22+，用普通用户运行：

```sh
cargo build --locked --release -p relay-agent
node scripts/relay.mjs install ./agent-home.toml
# 重新打开 DSH Desktop；首次绑定手机才需要下一步
node scripts/relay.mjs pair
```

如有 [Release](https://github.com/Wwupup/dsh-relay/releases)，先核对 `SHA256SUMS`。Linux 二进制需 `chmod +x`；Android 的 `unsigned.apk` 需自行签名，不能直接安装。预编译 Agent 可用 `--bin 路径` 跳过编译；不使用桌面插件时给 `install` 加 `--web`。`pair` 要求该电脑有管理网关的 SSH 权限，也可以只在可信管理机上生成二维码。Windows 快捷入口在 [scripts/windows](scripts/windows/)。

## 代码导航

| 目录 | 内容 |
| --- | --- |
| [crates](crates/) | Rust workspace：共享协议、网关、电脑 Agent |
| [desktop](desktop/README.md) | DSH 桌面插件、安装与兼容性测试 |
| [mobile](mobile/README.md) | 共享 Web 看板和 Rust 地址策略、Android 与鸿蒙外壳 |
| [deploy](deploy/) · [scripts](scripts/) | 服务定义、反代模板、跨平台安装和日常管理入口 |
| [docs](docs/README.md) | 部署、使用、架构、安全、迁移与维护 |

想修改或验证代码？从 [构建与测试](docs/development.md) 开始。已有旧版环境请先阅读 [升级与迁移](docs/operations.md)，不要在现有服务器上重复初始化。

## 开源与安全

本项目采用 [Apache License 2.0](LICENSE)，第三方组件见 [NOTICE](NOTICE)。二次分发请使用自己的签名和应用标识。不要提交实际网关地址、设备配置、密钥或真实会话截图。安全问题请按 [SECURITY.md](SECURITY.md) 私下报告。
