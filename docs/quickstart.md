# 快速部署：从空服务器连到一台电脑

[文档首页](README.md) · 目标：手机扫码后进入 `home` 的 DSH，关掉 App 再打开无需重扫。已有运行中的网关请跳到 [添加电脑](operations.md)，不要再次初始化。

## 1. 准备环境

- **服务器**：可信的独占公网 IPv4、Linux x86_64、systemd、支持 ACME `shortlived` IP 证书的 Caddy（验证环境 2.11.4）。准备有 sudo 权限的普通 SSH 账号。仅开放必要的 SSH、TCP 80 和 443。不要开放 17890 或 DSH 的端口。
- **电脑**：运行一次 DSH Desktop，确认能正常使用，再退出。安装 Node.js 22+，无需全局 npm 包。若只有独立 Web 服务，确认它只监听 `127.0.0.1`，记下端口。
- **构建机**：Rust 稳定版及 C 工具链；手机端还需要对应 SDK 与签名。已有与该网关匹配的安装包可跳过手机构建。软件包不随 Git 分发。

下文 `203.0.113.10` 是文档地址，所有命令都换成自己的 IPv4。先通过可信渠道核对 SSH 主机指纹。不要把服务器密码、令牌或签名文件写进仓库。

## 2. 启动网关（全新 Linux 服务器）

在服务器上的仓库根目录构建。若在其他机器[交叉编译](development.md)，把同架构的 `relay-server`、`deploy/setup.sh` 和 `deploy/dsh-relay.service` 放到同一个仅自己可读的空目录即可。

```bash
cargo build --locked --release -p relay-server
umask 077
mkdir -m 700 ~/relay-init
cp target/release/relay-server deploy/setup.sh deploy/dsh-relay.service ~/relay-init/
cd ~/relay-init
bash setup.sh 203.0.113.10 home:8080
```

`home` 是电脑 ID，`8080` 是 Web 模式下的本机端口，Desktop 模式忽略它。第一次就要两台电脑时追加 `work:8081`，并为第二台开放 TCP 9443。脚本会生成独立令牌、建立服务用户并启动回环服务，**不会覆盖现有 Caddy 站点**。

只在专用新服务器上，检查生成的 `Caddyfile.relay` 后采用它作为完整配置：

```bash
sudo install -m 644 /etc/caddy/dsh-relay.caddy /etc/caddy/Caddyfile
sudo caddy validate --config /etc/caddy/Caddyfile
sudo systemctl enable --now caddy
sudo systemctl reload caddy
systemctl is-active caddy dsh-relay
curl -sS -o /dev/null -w '%{http_code}\n' https://203.0.113.10/
```

两项服务应为 `active`。等待证书签发后，未登录访问 `/` 应返回 `401`，这不是网页登录入口。证书错误不要加 `-k` 绕过，见 [排障](troubleshooting.md)。

## 3. 安装电脑端（普通用户）

在电脑的仓库根目录执行。将生成的配置放到私人目录；每台电脑只拿自己的文件。

```sh
scp ubuntu@203.0.113.10:relay-init/agent-home.toml ./agent-home.toml
cargo build --locked --release -p relay-agent
node scripts/relay.mjs install ./agent-home.toml
node scripts/relay.mjs status
```

如果使用固定端口 Web，**将安装命令替换为** `node scripts/relay.mjs install ./agent-home.toml --web`。无用户服务管理器时加 `--no-startup` 并按 [电脑端指南](hosts.md) 手动运行。安装完成后重新打开 DSH。确保备份安全，再清理服务器暂存目录中的配置副本和电脑下载的副本。

## 4. 打包手机端（构建机）

```sh
python3 mobile/prepare.py --gateway 203.0.113.10
```

Windows 可使用 `python`。这一步把地址保存到本机，生成受限的 Web 来源和 Tauri 配置，不会写入任何电脑令牌。接着按目标系统选择一条路径：

- [Android 构建与签名](../mobile/README.md)：Linux / WSL 运行 `bash mobile/build-android.sh`，安装 `dist/DSH-Relay-android-arm64.apk`。
- [HarmonyOS 构建与签名](../mobile/harmony/README.md)：使用 DevEco Studio 完成授权、签名和安装。未签名 HAP 不能直接安装。

## 5. 验收连接

在持有 SSH 权限的已安装电脑上运行：

```sh
node scripts/relay.mjs ping
node scripts/relay.mjs pair
```

`ping` 应显示网关到电脑的往返时间。命令默认以 `ubuntu` 登录并调用 `sudo -n -u dsh-relay`。若该电脑不应持有 SSH 权限，或 sudo 要求交互密码，改用 [网关终端直接操作](hosts.md#ssh)。

手机打开 App 扫码；若提示 DSH 审批，核对 8 位码后在电脑批准。进入 DSH 后返回看板，确认 `home` 在线，退出再打开确认免重扫。详见 [日常使用](usage.md)。
