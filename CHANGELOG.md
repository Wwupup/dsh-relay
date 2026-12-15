# 更新日志 / Changelog

## 0.6.0 — 未发布 / Unreleased

- 通用 Android / HarmonyOS 客户端首次扫码核对网关 IPv4，后续使用本机密钥登录。固定地址构建仍可选。
- 新二维码携带网关地址。新客户端兼容旧二维码与 10 位手动码；旧客户端重新配对可用手动码。升级前见 [迁移说明](docs/operations.md)。
- 增加 Windows / Linux 安装回归、通用配对测试、Android 无签名构建和版本标签发布流程。
- Added universal mobile enrollment, legacy QR compatibility, host installer tests, CI and release packaging.

## 0.5.0 — 初始公开源码 / Initial public source

- 单一自托管 IPv4 网关，支持多台电脑、Windows / Linux Agent、Android / HarmonyOS 固定地址客户端和 DSH Desktop 插件。
- Single self-hosted gateway, multi-host relay, desktop plugins and fixed-address mobile clients.
