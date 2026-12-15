# 手机连接 · DSH Desktop 插件

**使用**：打开 电脑上原来的 DeepSeek Harness 窗口，在 DSH Relay 看板点电脑旁的「连接」。若手机显示配对码，核对桌面窗口右下角卡片上的 8 位码，再点「批准」。也可以按 `Ctrl+,` → **手机连接** 查看、拒绝或批准配对。看不到卡片时先将桌面窗口从最小化恢复。若手机已超时，从看板重新连接，不需要重新绑定网关。

**安全**：此卡片显示同一 Host 收到的所有 Harness 浏览器配对申请，并非只来自网关。官方申请列表不含可信的设备名称，Agent 的回环 IP 也不能证明身份，因此只用手机上实际显示的配对码核对。只有自己正在申请、两边配对码完全相同才批准；获批的浏览器有该 Host 的完整操作权限。网关信任和 Harness 登录是两套独立授权；`node scripts/relay.mjs manage` 撤销的是网关授权，不等于撤销 Harness 自己签发的 Cookie。

## 安装与更新

第一次部署见 [Windows / Linux 电脑端](../docs/hosts.md)。`node scripts/relay.mjs install ./agent-home.toml` 默认安装三个本地 bundle。仅安装、更新插件用 `node desktop/install.mjs`；取消注册用 `node desktop/install.mjs --remove`。此操作只处理当前用户 `desktop` profile，不改 `app.asar`，不读取 DSH 登录密钥。安装前先运行一次 DSH 以建立 profile；完全退出再打开以使变更生效。

Desktop 模式只接受 Host 发布的回环端口，绝不回退到配置的固定端口。Windows 使用进程标记；Linux 使用私有 Unix 套接字，详见 [端口跟随](../docs/architecture.md)。独立 Web 模式不使用这些插件，不能假设有相同的授权或触屏能力。

客户端仅在桌面主窗口注册 `settings.section` 与 `shell.overlay`，共享一个请求列表；使用内置 `remoteConnection.pairingRequests` / `decidePairing`，不自建审批 API，不请求登录链接，不导出凭据。审批不会自动重试。插件不启动第二个 Host，也不镜像电脑屏幕；手机是同一 Host 的另一个客户端，界面布局和当前选中的会话可能不同。

## 远程工作区

同一次安装还注册 `dsh-bundle-relay-remote`。DSH 0.3.0 自己提供工作区列表、搜索、切换与会话；本插件不复制数据库。手机与桌面的当前选中项、展开状态可以不同。刷新已打开的页面后生效，更新已加载的模块若未热重载，请在当前任务完成后重开 DSH。

- 在 Host 的 `webserver/index-inject` 阶段加入兼容脚本，仅对非桌面 HTTPS 页面补齐缺失的 `Promise.withResolvers` 和 `AbortSignal.any`。缺少 CSS 锚点定位的 WebView 使用视口内的菜单布局。
- 桌面 Host 只提供原生目录选择器时，HTTPS 页面不再调用电脑的系统弹窗。已获 `directoryPicker/pick` 权限的客户端使用页面内对话框，输入**电脑已有目录的绝对路径**，确认后仍由 DSH 自己接收并校验。可取消，不提供远程磁盘枚举或创建文件夹接口。已挂载 `browse` 的 Host 继续用官方选择器。桌面端和回环 HTTP 不变。
- `node desktop/tests/remote.cjs` 在 WSL 中模拟缺少上述能力的浏览器，覆盖启动顺序、权限、菜单边界、取消与路径提交。真实工作区的切换测试只操作空白会话，不提交任务。

## 手机停止生成

`dsh-bundle-relay-touch` 仅在 HTTPS 顶层触屏页面启用。它保留 DSH 的发送和队列操作，只处理当前输入框已提供的「停止生成」，防止桌面版的鼠标按下处理把焦点强行移回编辑器。按下与点击之间会话或轮次变化时不发出停止；权限由 `session/cancel` 及 Host 校验。通过原有 SessionFace 发送一次取消，绝不自动重试。Host 接收不代表运行已结束；若未收到状态推送则调用 `sessions.refresh()` 核对，12 秒未确认会给出提示。停止当前轮不清空队列，也不等同于终止所有后台作业。

## 回归测试

安装 `mobile` 的 Playwright 和 Chromium 后，在 WSL 仓库根目录运行 `npm ci --prefix desktop/tests && node desktop/tests/pairing.cjs`。测试基于真实 React 与 Chromium，模拟 Cordis 插槽和两项 Remote 调用，覆盖桌面限定、双视图、拒绝合成点击、审批与拒绝、到期清理、卸载停止轮询。测试依赖不随插件安装。

可选触屏集成测试：两套测试依赖安装好后，WSL 仓库根目录运行 `DSH_TOUCH_TEST=1 cargo test -p relay-server --locked mobile_browser -- --ignored --nocapture`。在隔离的 Chromium 里加载真实触屏插件，使用测试 SessionFace，经真实网关和 Agent 将请求发给回环模拟 Host。覆盖重复点按、丢失状态推送、拒绝、断线、超时与轮次变化，不会停止用户会话。
