# 按症状排查

[文档首页](README.md) · 第一步先分清是手机到网关、网关到 Agent，还是 Agent 到 DSH。不要通过关闭 TLS 验证、把 DSH 改成公网监听或清空授权文件来试错。

## 三步定位

1. **管理机**：`curl -sS -o /dev/null -w '%{http_code}\n' https://203.0.113.10/`（换自己的 IP）。证书验证成功且返回 `401` 是预期结果。Windows 用 `curl.exe`，输出目标改为 `NUL`。
2. **电脑**：`node scripts/relay.mjs status` 看本地服务，`node scripts/relay.mjs ping` 看网关能否通过隧道联系该设备。没有管理 SSH 的电脑，改在 [服务器终端](hosts.md#ssh) 执行 ping。
3. **DSH**：Desktop 模式重新打开 DSH，检查「设置 → 手机连接」。Web 模式在本机确认 `127.0.0.1` 的实际端口和认证方式，服务在线与完成 DSH 登录是两回事。

| 现象 | 检查与操作 |
| --- | --- |
| 找不到 `desktop` profile | 用运行 DSH 的账号启动一次桌面应用，检查 `DSH_HOME`。只有 `dsh web` 时改用 `--web`，不要复制 Windows profile 到 Linux。 |
| WSL 报 `Failed to connect to bus` | 使用 `install ... --no-startup`，然后前台运行 `~/.dsh-relay/relay-agent`。这不会让 WSL 在 Windows 重启后自行运行。 |
| 提示拒绝覆盖配置 | 备份并检查私有目录中的 `agent.toml`，确认设备 ID、网关和模式。不要通过删除整个目录强行安装。 |
| SSH 提示主机密钥或 sudo 错误 | 在可信渠道重新核对主机身份、账号和 sudo 权限。不要禁用主机指纹校验。 |
| 无法锁定网关或二维码不匹配 | 核对已保存的 IP，更新 Android 系统 WebView。旧 App 不识别新码时可用 10 位码。切换网关见 [迁移说明](operations.md)。 |
| 无法打开配对窗口 | 已有配对窗口时先取消或等 3 分钟。手机与服务端地址要一致；手动码只在本次窗口有效。 |
| 扫码后还要电脑确认 | 这是 DSH 自身授权。恢复桌面窗口，检查右下角或「设置 → 手机连接」，只批准本人匹配的 8 位码。 |
| 设备在线但连接失败 | 看 `dsh_port`、额外设备公网端口、Caddy 配置和 DSH 认证页。旧版纯文本 `authentication required` 不支持内嵌配对。 |
| 工作区不一致、电脑弹选择框 | 确认连接的是同一 Host、同一 profile。检查桌面插件，重开 DSH，返回看板再进。Web 模式没有桌面插件。 |
| IP 被限流 | 检查配对码和出口网络。连续无效凭证触发的 24 小时限制跨服务重启生效，不要反复提交。 |
| 证书报错 | 检查设备时钟、证书 IP、80/443、Caddy 签发和续期日志。不要安装来源不明的根证书。 |
| 手机操作慢 | 分别记录看板总耗时和 `ping`，同一网络多次测量再换 Wi-Fi/蜂窝复测。慢在首个请求还是全部请求？不要把模型推理时间算成隧道延迟。 |

## 查看日志

```sh
# 云端
systemctl is-active caddy dsh-relay
sudo journalctl -u dsh-relay -u caddy --since '10 min ago' --no-pager
# Linux 电脑，使用用户服务时
journalctl --user -u dsh-relay-agent --since '10 min ago' --no-pager
```

Windows 查看任务计划程序中的 `DSHRelay-Desktop`。反馈问题时只提供平台、版本、模式、复现步骤、状态码及脱敏错误，不要附带完整日志、二维码或配置。
