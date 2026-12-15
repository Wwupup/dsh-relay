# 参与贡献 / Contributing

欢迎中文或英文 Issue 与 PR。Use Chinese or English. For security issues, follow [SECURITY.md](SECURITY.md) instead of filing a public issue.

## 提交前

1. 从公开仓库的 `main` 建立功能分支。每个 PR 解决一件事，说明用户可见的变化、复现方法和验证范围。
2. 使用文档示例地址和临时目录，不要使用真实 DSH 会话或生产网关。不得提交个人配置、IP、二维码、签名文件、客户端安装包或私有 Git 历史。
3. 运行下方检查，修改移动端或桌面插件时再运行 [浏览器回归](docs/development.md)。说明哪些平台实际运行过，哪些仅编译通过。协议或操作改变时更新文档及 [CHANGELOG](CHANGELOG.md)。

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
python3 mobile/prepare.py
(cd mobile/src-tauri && cargo fmt --all --check && cargo test --locked -p relay-mobile-core)
git diff --cached --check
```

Branch from public `main`. Use temporary profiles and synthetic data only. Include a focused regression test and describe exactly what you ran. The [development guide](docs/development.md) covers browser and device checks. Never include deployment files, signing keys, real IPs, QR codes or private history.

## 维护者发布 / Releases

普通提交和 PR 只构建、测试，不发布。发布前完成两端真机验收，核对版本号和变更记录。仅在确认提交属于公开历史后推送对应的新 `vX.Y.Z` 标签，勿批量推送标签。CI 核对版本并在所有任务通过后发布 Linux 静态网关与 Agent、Windows Agent、未签名 Android APK 和 `SHA256SUMS`。鸿蒙签名调试包以及本机 `dist/` 不参与发布。

Only a matching `vX.Y.Z` tag triggers publication after checks pass. Verify hardware behavior first. CI uses a clean checkout without mobile signing credentials. Do not upload personal builds.
