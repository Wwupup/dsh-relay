# 电脑端：Windows、Linux

[文档首页](README.md) · [网关初始化](quickstart.md) · [插件细节](../desktop/README.md)

## 先选模式

| | Desktop（默认） | Web（`--web`） |
| --- | --- | --- |
| 前提 | 兼容的 DSH Desktop、`profiles/desktop/package.json` 和可用的插件 API | 已启动、仅绑定 `127.0.0.1` 的独立 DSH Web |
| 本机端口 | 插件跟踪当前 Host，退出后断开 | 使用 `agent.toml` 的 `dsh_port`，不会自动发现 |
| DSH 功能 | 插件提供审批卡片、工作区及触控兼容 | 取决于原有 Web 服务，Relay 不安装插件 |
| 适用情况 | 访问同一桌面 Host | 无桌面、无兼容 profile 或不希望修改 profile |

Windows 已在 DSH Desktop 0.3.0 使用。Linux 已通过临时 profile、插件生命周期和 Agent 的 Unix 通道测试，尚未验收原生图形桌面。**没有兼容 DSH Desktop 时，不要手工伪造 profile**。Web 模式也要求实际存在对应的 DSH Web 服务。

## WSL / Linux：已有 `dsh web`

WSL 中的 DSH 和 Windows 上的 DSH 是两个 Host。要访问 Windows 当前工作区请直接使用 Windows Agent，不要把相同设备令牌发给 WSL。对于独立 Linux Host，建议从 Web 模式开始：

```bash
# 终端一，在要使用的 Linux 工作区启动 DSH，端口须与 agent-home.toml 一致
dsh --version
dsh web --host 127.0.0.1 --no-open --port 8080

# 终端二，在 Linux 中的项目根目录；WSL 没有 systemd 用户总线时
cargo build --locked --release -p relay-agent
node scripts/relay.mjs install ./agent-home.toml --web --no-startup
~/.dsh-relay/relay-agent
```

保持两个进程运行。WSL 测试中的 DSH Web `0.3.0-rc.2` 返回 HTML 登录表单，首次进入仍需按 **DSH 自己的提示** 完成授权。`0.2.1-rc.2` 在未登录时只返回纯文本 `401`，虽然可转发，但无法直接从 App 完成首次登录。应换用提供浏览器登录表单的版本；不要把本机登录链接拼到网关地址，也不要关闭 DSH 认证。

## 一条命令安装

使用运行 DSH 的普通用户，先退出 DSH。在仓库根目录执行其中一条：

```sh
node scripts/relay.mjs install ./agent-home.toml
node scripts/relay.mjs install ./agent-home.toml --web
node scripts/relay.mjs install ./agent-home.toml --bin /path/to/relay-agent --no-startup
```

配置来自 `relay-server provision`，不要传入云端 `server.toml`。安装器以该格式为输入，按所选模式写入 `desktop`，不会改动下载文件。先验证配置，再安装 Agent 和必要的本地插件，默认注册用户自启。不会覆盖不同的既有 `agent.toml`。`--no-startup` 跳过服务注册，不会关闭已在运行的服务。

默认查找本机 `target/release/relay-agent[.exe]`，再查 `dist/`；不同架构、跨编译输出或自定义 Cargo 产物路径请传 `--bin`。使用本仓库构建的带 `--check` 的 Agent。Node.js 22+ 用于安装和管理，不需要常驻 Node 服务。`DSH_HOME` 可指定 DSH 根目录，默认 `~/.dsh`；不是 `profiles/desktop` 目录。更新和卸载时使用同一环境变量。

| 平台 | 私有安装目录 | 登录服务 | 手动启动（仅在服务未运行时） |
| --- | --- | --- | --- |
| Windows | `%LOCALAPPDATA%\DSHRelay` | `DSHRelay-Desktop` 计划任务 | PowerShell：`& "$env:LOCALAPPDATA\DSHRelay\relay-agent.exe"` |
| Linux | `~/.dsh-relay` | `systemd --user` 的 `dsh-relay-agent.service` | `~/.dsh-relay/relay-agent` |

- Windows：新安装的目录 ACL 仅授予当前账号和 SYSTEM；安装器调用 [计划任务脚本](../deploy/desktop-login.ps1)。Release 程序不弹出控制台。更新前先 `disable`，避免文件被占用。
- Linux：需要可用的用户会话和 systemd 用户总线。没有可用用户总线时安装器会提示改为手动启动；容器或 WSL 也可显式使用 `--no-startup` 并手动运行。前台模式可直接看连接日志。
- Linux：私有目录权限须为 `0700`，配置 `0600`；Desktop 套接字路径需短于 104 字节。首次安装后重新打开 DSH。

## 常用操作

| 在 `node scripts/relay.mjs` 后追加 | 作用 |
| --- | --- |
| `status` | 查看本机设备 ID、模式及登录服务注册状态，不等于在线 |
| `enable` / `disable` | 注册并启动 / 停止并取消登录启动，不动 DSH 数据 |
| `remove` | 取消自启并移除 Desktop 插件注册，保留配置、插件文件和本地链接；手动启动的进程需自行退出 |
| `ping` | 经 SSH 检查网关 ↔ 当前电脑，不能证明 DSH 页面能打开 |
| `pair` / `manage` | 生成一次性手机二维码 / 撤销手机授权 |

Windows 双击入口只在 [scripts/windows](../scripts/windows/)：`pair.cmd`、`manage.cmd`、`open-harmony.cmd`。最后一个只供鸿蒙开发，不需要运行它来启动 Agent。

<a id="ssh"></a>
## SSH 管理与最小权限

`pair`、`manage`、`ping` 从本地 Agent 配置取网关 IPv4，使用系统 `ssh` 并强制核对已保存的主机指纹。非 `ubuntu` 用户可设置 `DSH_RELAY_SSH_USER`。命令需要目标服务器允许该登录账号非交互地以 `dsh-relay` 身份执行相应命令。不要给每台被控电脑分发网关管理员密钥。

也可以只在可信终端登录服务器，按需执行一条，无需给被控电脑 SSH 权限：

```sh
sudo -u dsh-relay /usr/local/bin/relay-server trust /var/lib/dsh-relay/server.toml
sudo -u dsh-relay /usr/local/bin/relay-server manage /var/lib/dsh-relay/server.toml
sudo -u dsh-relay /usr/local/bin/relay-server ping home /var/lib/dsh-relay/server.toml
```

## 不使用安装器

只使用 Web 模式时，Agent 本身不依赖 Node。将二进制和 `agent.toml` 放到仅自己可读写的目录，设 `desktop = false`、填入实际回环端口，直接执行 `relay-agent /绝对路径/agent.toml`。使用 `--check` 加配置路径只检查文件，不会建立网络连接。配置字段见 [Agent 示例](../crates/relay-agent/config.example.toml)。
