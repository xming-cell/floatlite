# FloatLite

低内存的 Windows 桌面常驻悬浮窗。核心取舍：**常驻的只有 Rust 原生壳**（托盘、悬浮球、全局热键、窗口管理），**界面（WebView2 + Vue）按需创建、关闭即销毁**；不常驻 Electron/Python/Node 运行时。

当前状态：切片 001（骨架）与 002（界面视觉设计）已完成，tag `slice-001` / `slice-002`；002 在 2026-12-17 补充了 10 张展示板（划词、内容、输入、反馈、历史、设置、引导、菜单、003 快窗、图标实验室）并把应用图标改为双气泡。**下一片为 003 面板架构重构与启动/内存优化**（原 002）：面板独立 `--panel` 子进程、原生快窗、挂起/超时销毁；AI 对话为 004，感知/推理 worker 为 005，全系统划词为 006（排在 005 之后，依赖原生快窗与 AI 引擎）。视觉基线（默认主题瓷白松石）见 `frontend/design/README.md`，当前 exe 界面与悬浮球仍是 001 的实现。AI 对话 / OCR / 本地推理尚未接入（见 `SLICES.md`）。

## 技术栈

| 层 | 选择 |
|----|------|
| 常驻壳 | Rust + Win32（`windows` 0.101），无控制台，单 exe |
| 悬浮球 | Win32 分层窗口 + `UpdateLayeredWindow` 自绘（无控件库） |
| 面板 | `wry` 0.58.2 + WebView2，`WebView` 随面板窗口创建/销毁 |
| 前端 | Vue 3 + Vite 8 + TypeScript 6，`vite-plugin-singlefile` 打成单个 HTML，`include_str!` 嵌进 exe |
| 桥接 | wry IPC：前端 `window.ipc.postMessage(JSON)` → Rust `cmd` 白名单（`close/ping/drag`）→ 主线程事件队列 |
| 门禁 | `scripts/check.ps1`（前端 install/typecheck/build + cargo fmt/clippy/test/release，支持 `-SkipInstall/-FrontendOnly/-RustOnly/-Fast`）；`scripts/latency.ps1` 量化热键→面板可见延迟 |

更完整的选型理由与决策见 `docs/decision-log.md`。

## 环境

- Windows 10/11 x64；**WebView2 Runtime**（本机 159.0.4402.55，系统自带更新）
- Rust stable（本机 cargo/rustc 1.100.1，`cargo` 在 `%USERPROFILE%\.cargo\bin`，脚本已自动加 PATH）
- Node.js + pnpm（本机 node v26.13.1、pnpm 12.16.1）

## 首次安装 / 构建

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build
cargo build --release
```

产物：`target\release\floatlite.exe`（前端已内嵌；`frontend\dist` 被忽略，但 cargo 构建前必须存在——`build.rs` 会检查）。

开发模式（改前端不重编 exe，仅 debug 构建可用）：

```powershell
# 终端 A
pnpm --dir frontend dev
# 终端 B（先确保 frontend/dist 存在，build.rs 仍会检查）
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo run -- --dev-url http://127.0.0.1:5173/
```

- `--dev-url` 只接受 `http://127.0.0.1:*` / `http://localhost:*`，release 构建直接拒绝；`--devtools` 同样仅 debug 生效。
- Vite 支持 HMR：改 `frontend/src` 保存后面板内自动更新；wry IPC 在 dev URL 下同样可用（`window.ipc` 由壳注入）。
- 需要 DevTools 时用 `--devtools` 启动，会自动打开 DevTools 窗口。

更完整的启动、查看、日志、停止与排障步骤见 [DEV.md](DEV.md)。

## 运行

```powershell
Start-Process .\target\release\floatlite.exe
```

- **悬浮球**：主屏右下角，蓝色聊天气泡；左键按住可拖动；左键单击开/关面板；右键菜单（打开面板 / 退出 FloatLite）。
- **全局热键**：`Ctrl+Shift+Space` 开/关面板。
- **面板**：420×600 逻辑像素，按系统 DPI 缩放，贴着悬浮球并夹进工作区；标题栏可拖动；X / Esc 关闭；关闭即销毁该实例的 WebView2 进程。
- **托盘**：左键切换面板，右键菜单退出（Win11 可能默认收在溢出区）。

## 视觉基线（002）

默认主题为 **瓷白松石（组件 02 + 配色 02）**：420×600 逻辑像素，浅色画布、松石绿主色、衬线标题。入口为 `frontend/design/index.html`（`pnpm --dir frontend dev` 后访问 `/design/index.html` 或直接打开文件），选型、tokens、界面/状态/原生层规范见 `frontend/design/README.md`。

002 只产出静态稿与原生层规范：当前 exe 的深色界面与蓝色悬浮球尚未按稿替换，属后续切片落地。
托盘与窗口图标已在 2026-12-17 图标修订中更新为 `assets/icon.ico`（`include_bytes!`，重新构建后生效）；exe 文件本身的图标资源与悬浮球仍待后续切片。

评审修订（2026-12-16 反馈）：窗口/输入区 20px 圆角，删除空态快捷 chips，输入区左下改为可展开的加号菜单（上传文件或图片 / 截图提问），设置页新增 AI 配置入口与 `screens/ai.html`（仅视觉提案、无明文密钥输入）；图集更新为 5 屏 + 8 状态。

补充设计（2026-12-17）：新增 10 张展示板——`selection.html`（划词工具条 / 追问卡片 / 历史边界）、`content.html`（Markdown、消息与回底）、`input.html`（多行、附件、发送↔停止、右键菜单、拖拽）、`feedback.html`（错误、限流、连接测试、toast）、`history-more.html`（搜索、行菜单、重命名、删除确认）、`settings-more.html`（外观模式 / 主题切换 / 热键录制 / 语言 / 数据导出 / 检查更新 / 关闭行为）、`onboarding.html`（首次启动 3 步）、`menus.html`（托盘 / 悬浮球菜单与五状态）、`quick-window.html`（003 快窗首帧 / 接续 / 失败兜底）、`icon-lab.html`（旧→新、四候选、9 档与场景）；`index.html` 已收录。这些仍只是静态视觉规范，不接功能。

图标修订（2026-12-17）：桌面 / 应用图标为**双气泡**（松石圆角方块 + 一大一小两枚白色气泡，主气泡路径不变；界面 `.mark` 仍用单气泡）；`scripts/gen_icon.py` 生成 9 档 `assets/icon.ico`（16–128 32bpp DIB + 256 PNG，≤16 去透明边距），当前 119335 bytes、SHA-256 `B49E7A1192A272DF673D8106CE0281AECD57E8FB00D044A9E120AEEF60047090`；`native.html` 托盘 / 图标区同步，`icon-lab.html` 展示旧稿、四候选与采用稿。

## 一键检查

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\check.ps1
```

通过标准：退出码 0 且最后输出 `CHECK OK`。

常用变体：`powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\check.ps1 -SkipInstall -Fast`（输出 `FAST OK`）、`-SkipInstall -FrontendOnly`（`FRONTEND OK`）、`-SkipInstall -RustOnly -Fast`（只查 Rust）。`-FrontendOnly` 与 `-RustOnly` 互斥（退出码 2）。

测延迟（release exe，默认 5 次、阈值 150 ms）：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\latency.ps1
# 直接向消息循环投递热键消息，跳过键盘注入：
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\latency.ps1 -Direct -Json
```

脚本退出码 0/1 表示是否达标；会先拒绝已有 `floatlite` 进程。

运行日志默认在 `%LOCALAPPDATA%\FloatLite\logs\floatlite.log`（可用 `--log-file <path>` 覆盖）；启动阶段、热键、面板创建/显示/关闭、IPC 命令名都会写入，不记录 IPC 原始内容。

看内存：

```powershell
& .\scripts\mem.ps1
```

`mem.ps1` 以 `floatlite.exe` 为根收集子进程，输出每个进程的 WorkingSet / PrivateBytes 及合计；私有工作集可用 `Get-Counter "\Process(floatlite)\Working Set - Private"` 或 `Win32_PerfFormattedData_PerfProc_Process.WorkingSetPrivate` 采样。

## 实测数据（001，本机 2560×1600 @144 DPI）

- 首次空闲（未开面板）：WorkingSet 11.26 MB / PrivateBytes 1.66 MB / 私有工作集 1.2 MB，`webview2=0`。
- 打开面板：7 个进程（floatlite + 6 个 msedgewebview2），私有工作集合计 **114.28 MB**，PrivateBytes 合计 188–221 MB，WorkingSet 合计 388–408 MB。
- 关闭面板（X / Esc / 热键）：`webview2=0`；5 次开合后 WorkingSet 3.41–3.54 MB、私有工作集 1.15–1.51 MB（稳定无增长）；宿主 PrivateBytes 仍约 36 MB。
- 热键 → 面板可见：1.3–2.0 s（4 次）。
- 2026-12-16 复测热键 → 面板可见：997.6 / 1217.5 / 1248.1 / 1183.7 / 1126.7 ms（中位数 1183.7 ms）；`-Direct` 模式 1886.3 / 1832.4 ms。仍超 150 ms 预算。

**已知缺口**（输入到 003，见 `SLICES.md`）：面板打开增量内存（私有 WS ~114 MB）与启动延迟（1.3–2.0 s）都超出初始预算（≤80 MB / ≤150 ms）；关闭后宿主私有提交 ~36 MB。单实例、多显示器、托盘溢出引导未做。

## 文档怎么读

`frontend/design/README.md`（002 视觉基线）→ `DEV.md`（本地 dev 模式速查）→ `AGENTS.md`（规则与命令）→ `SLICES.md`（切片队列）→ `SPEC.md`（当前切片）→ `LOG.md`（历史与实测）→ `TROUBLESHOOTING.md`（坑）→ `docs/decision-log.md`（不可逆决策）。

## 目录

```text
floatlite/
├── src/                 常驻壳（分层）
│   ├── lib.rs           库入口，供 main.rs 与测试复用
│   ├── main.rs          薄入口（#![windows_subsystem = "windows"]）
│   ├── app.rs           事件循环、State、热键/托盘/面板调度
│   ├── cli.rs           参数解析（--dev-url / --devtools / --log-file）
│   ├── events.rs        全局事件队列
│   ├── logging.rs       文件日志
│   ├── core/            纯函数：geometry / layout / ipc（带单元测试）
│   ├── platform/        Win32 包装：win / tray
│   └── ui/              orb / panel（WebView2 生命周期 + IPC）
├── frontend/            Vue + Vite 面板（单文件产物）
│   └── design/          002 视觉基线静态稿、tokens、原生层规范、补充展示板与 README
├── assets/icon.ico      内嵌图标（scripts/gen_icon.py 生成）
├── scripts/             check.ps1 / mem.ps1 / latency.ps1 / gen_icon.py
├── docs/shots/          001/002 验收截图
├── docs/decision-log.md
├── Cargo.toml / Cargo.lock / build.rs
└── AGENTS.md / SPEC.md / SLICES.md / LOG.md / README.md / TROUBLESHOOTING.md / DEV.md
```
