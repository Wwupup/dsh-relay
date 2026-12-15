# 运行维护与迁移

[文档首页](README.md) · [服务与命令](hosts.md) · [安全与撤销](security.md)

## 增加一台电脑

首次部署时最简单：`bash setup.sh 203.0.113.10 home:8080 work:8081`。对于已运行的网关，不要重新执行 `setup.sh` 或在原目录运行 `provision`。

1. 备份当前配置及状态。选一个未占用的设备 ID 和**从未分配给其他电脑**的公网端口，例如 `work` 与 `9443`。ID 为 1–63 位小写字母、数字及中间的短横线。
2. 在受保护的终端用 `relay-server token` 生成独立令牌。按 [网关示例](../crates/relay-server/config.example.toml) 分别在 `[devices]` 和 `[ports]` 增加同名条目。保留原设备的端口和令牌。
3. 按 [Agent 示例](../crates/relay-agent/config.example.toml) 创建私有 `agent-work.toml`，复制同一网关地址和新设备专属令牌，`device = "work"`；`dsh_port` 是本机回环端口。**不要把整个 server.toml 传给电脑**。
4. 在维护窗口内按下面流程验证并应用配置，开放新端口。重启网关会断开已有会话。新电脑按 [电脑端指南](hosts.md) 安装；已配对手机无需重新打包或扫码。

以下假定专用 Caddy 主配置与快速部署一致。若有自定义配置，先合并差异，不要直接替换：

```bash
sudo -u dsh-relay /usr/local/bin/relay-server caddy /var/lib/dsh-relay/server.toml > Caddyfile.relay
sudo caddy validate --adapter caddyfile --config Caddyfile.relay
# 仅在校验通过并人工核对后应用
sudo install -m 644 Caddyfile.relay /etc/caddy/Caddyfile
sudo systemctl restart dsh-relay
sudo systemctl reload caddy
```

## 备份与恢复

| 位置 | 保留内容 |
| --- | --- |
| 网关 `/var/lib/dsh-relay/` | `server.toml` 与 `server.state` 配套备份；后者包含授权、停用和限流状态 |
| 网关 `/etc/caddy/Caddyfile` | 实际反代配置，另记录服务版本、使用端口、防火墙规则 |
| 各电脑私有目录 | `agent.toml`，不要复制运行时的 `.lock`、`.sock`、`.endpoint` |
| 构建机 | `mobile/gateway.txt`、Android 签名材料、鸿蒙签名与设备授权材料，另行加密保存 |

恢复到同一 IP 时，先停服务，恢复配置和最新状态、服务账号及文件权限，然后启动并验证。旧状态文件可能恢复已撤销的授权，不确定时重新登记设备。不要将一台手机的私钥导出给另一台手机。

## 更新与换机

- 更新 Agent：确认无关键操作，`node scripts/relay.mjs disable`，关闭手动运行的进程和 DSH，备份配置后用同一份输入重新 `install`，再打开 DSH。仅更新插件可用 `node desktop/install.mjs`。卸载见 [电脑端](hosts.md)。
- 换网关 IP：同步修改服务器和各 Agent 的 `gateway`、重新生成反代配置并验证证书。先撤销旧手机授权，清除 App 数据或卸载重装后重新扫码；这会清除手机端密钥和会话，不会删除电脑工作区。通用包无需重编译。固定包须另用 `python3 mobile/prepare.py --gateway 新IPv4` 重建。新来源可能需要 DSH 重新授权。
- 0.5 → 0.6：先更新网关可执行文件并在维护窗口重启服务，保留 `server.toml` 和 `server.state`。旧 App 已绑定的密钥仍可登录；若其无法扫描新码可用 10 位码。新 App 也能扫旧码。以同一签名和应用标识覆盖安装并保留数据时，固定包可沿用原 IP；通用包发现旧密钥但没有地址时，点「用本机密钥登录」，手动确认原网关 IP，不会自动猜测地址。签名改变或密钥丢失时须重新配对。
- 旧双节点 0.4 → 单节点 0.5：协议和配置不兼容，网关、电脑、手机须配套更新。旧鸿蒙来源下的密钥不能沿用，需重新扫码。升级前请单独备份私有配置，不要上传到仓库。
- 定期检查 Caddy 自动续期及短期 IP 证书。不要依赖到期后才收到手机报错；服务器离线时没有备用路由。
