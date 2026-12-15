# 架构与连接生命周期

[文档首页](README.md) · [安全边界](security.md) · [配置与维护](operations.md)

```mermaid
flowchart LR
    P[App 本地看板] -->|HTTPS 443| C[Caddy]
    V[App 中的 DSH 页面] -->|HTTPS / WSS| C
    C -->|127.0.0.1:17890| S[relay-server]
    A[relay-agent] -->|出站 WSS + Yamux| C
    A -->|回环 HTTP| D[DSH Host]
    D -.本机端口和生命周期.-> A
```

箭头表示谁建立连接。网关能通过已有的反向隧道给 Agent 下发请求，不需要直接连入电脑。每台电脑使用一个独立 ID 和 256 位随机令牌。看板、扫码和设备签名逻辑随 App 安装，不由公网分发。

## 打开一次会话

1. 手机本地页 `https://tauri.localhost/` 向已确认的网关申请一次性挑战并签名。登录成功后，管理令牌只保存在本地页内存中，管理会话上限 12 小时。
2. 网关为可用电脑签发短时单次票据。手机通过表单 POST 将票据交给选中设备的来源，换取 HttpOnly 会话；票据不进 URL。DSH 自己仍可要求授权。
3. 网关为 HTTP 请求打开 Yamux 子流。Agent 仅连接本机回环地址，调整本地 Host 和 Origin，流式转发普通响应、SSE 和 WebSocket。通用代理不硬编码 DSH 业务 API；桌面兼容插件是独立的版本适配层。
4. 隧道断开时已有流结束。Agent 带抖动退避重连，不重放提交、停止或其他业务操作。手机返回看板可重新领取连接票据。

## 三类端口不要混淆

| 端口 | 所在位置 | 作用 |
| --- | --- | --- |
| 443、可选的 9443–9474 | 云端公网 | 主设备、额外电脑的独立 Web 来源；管理与隧道接入用 443 |
| 17890（默认） | 云端回环 | Caddy 转给 Rust 网关的入口，只在同机开放 |
| `dsh_port` 或动态端口 | 电脑回环 | DSH 自己的服务，不能暴露到公网 |

每个网关最多配置 33 台电脑。不同端口隔离 Web 存储，但浏览器 Cookie 不按端口隔离，所以额外设备另有代理 Cookie 分区。端口不可随意分配给另一台电脑。这不是多租户安全边界。

## 电脑端如何跟随 DSH

- Windows：插件原子写入端口、PID 和实例 ID。Agent 定期校验进程名、存活和启动时间，避免读到陈旧标记。
- Linux：插件在 `~/.dsh-relay/desktop.sock` 原子发布 Unix 套接字。Agent 核对目录权限、套接字和对端 UID，只读两个字节的端口。插件卸载、进程退出或通道异常时丢弃连接；旧 socket 文件不能单独激活隧道。
- Web：没有插件生命周期，以配置端口为准。即使 DSH 没启动，Agent 也可能在线。

## 源码入口

[Agent](../crates/relay-agent/src/main.rs) · [桌面插件](../desktop/plugin/lib/index.js) · [隧道](../crates/common/src/tunnel.rs) · [代理](../crates/common/src/proxy.rs) · [认证](../crates/relay-server/src/trust.rs) · [路由](../crates/relay-server/src/web.rs) · [手机看板](../mobile/web/app.js)
