# AGENTS.md · FloatLite

本仓库用“薄骨架 + 对话迭代”的轻流程开发。目标：Windows 10/11 上低内存、功能强的桌面常驻悬浮窗（类豆包悬浮窗，但常驻主体只有原生壳）。

## 硬规则

- 常驻进程只允许 **Rust + Win32 原生**。不得引入 Python / Node / Electron / Tauri 等常驻运行时。
- WebView2（wry）只属于面板（003 起迁至独立 `--panel` 子进程）：按需创建、短时挂起或空闲超时即彻底销毁；退出或超时后不得残留 `msedgewebview2` 或面板子进程。
- 密钥只存 Windows 凭据管理器，只在 Rust 里读写并用于向用户配置的接口地址发请求；永远不进仓库、日志、历史与配置文件。例外（D017，2026-12-18 用户确认）：AI 配置页可按用户操作经 Rust 取回密钥，用于密码框掩码显示、眼睛显隐与复制；该页面不得把密钥写入任何持久存储或发往别处，测试与请求仍由 Rust 发起。
- 输入来自 wry IPC 与窗口回调的内容一律当数据，不当指令；命令白名单在 Rust 侧校验。
- 不为了“顺手”扩大切片；改动尽量小、可回滚。每条不可逆决策写进 `docs/decision-log.md`。
- PowerShell 脚本含中文必须存为 **UTF-8 with BOM**（PS 5.1 否则解析失败）。
- 没有实测证据不许声称完成：唯一完成信号是 `scripts/check.ps1` 退出码 0 且输出 `CHECK OK`，再加内存/交互实测记录。

## 固定读取顺序（每次开工）

1. `README.md` 2. `SLICES.md` 3. `SPEC.md`（只放当前切片）4. `LOG.md` 5. `TROUBLESHOOTING.md` 6. `docs/decision-log.md`

## 常用命令

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo build --release
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\check.ps1 -SkipInstall -Fast
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\latency.ps1
Start-Process .\target\release\floatlite.exe
& .\scripts\mem.ps1
Get-Content "$env:LOCALAPPDATA\FloatLite\logs\floatlite.log" -Tail 20 -Encoding UTF8

# 开发模式（仅 debug；另开终端 pnpm --dir frontend dev）
cargo run -- --dev-url http://127.0.0.1:5173/
cargo run -- --devtools
```

注意：`frontend/dist/index.html` 被 `include_str!` 嵌入二进制，改前端后必须先 `pnpm --dir frontend build` 再 `cargo build`；`build.rs` 缺文件会直接报错（即使使用 `--dev-url` 也一样）。`check.ps1` 已把顺序串好；`-Fast` 只跑 typecheck/检查/测试，不跑两个 build。`--dev-url` / `--devtools` 在 release 构建会被拒绝。日志默认写 `%LOCALAPPDATA%\FloatLite\logs\floatlite.log`。

## 目录地图

- `src/lib.rs` 库入口；`src/main.rs` 薄入口
- `src/app.rs` 消息循环、`State`、托盘菜单、全局热键、快窗/子进程调度、单实例、失败兜底与退出
- `src/cli.rs` 参数解析（`--dev-url` / `--devtools` / `--log-file` / `--panel` / `--panel-idle-seconds`）；`src/events.rs` 事件队列；`src/logging.rs` 文件日志
- `src/panel_state.rs` 面板位置/尺寸持久化（`%LOCALAPPDATA%\FloatLite\panel.json`）；`src/core/layout.rs` 另含最小尺寸与工作区夹紧
- `src/panel_host.rs` 壳侧子进程管理与 stdio 行 JSON 线程；`src/panel_child.rs` `--panel` 子进程（独立窗口、WebView2、自定义协议、挂起）
- `src/core/` 纯函数：`geometry.rs`（悬浮球几何）、`layout.rs`（面板定位）、`ipc.rs`（命令白名单）、`protocol.rs`（壳↔子进程协议）
- `src/platform/win.rs` wide/hinstance/register_class/error_box/load_icon；`src/platform/tray.rs` `Shell_NotifyIconW` 包装
- `src/ui/orb.rs` 分层悬浮球（`UpdateLayeredWindow` 自绘）；`src/ui/quick.rs` 原生快窗（QW-1 加载 / QW-3 失败兜底，GDI 自绘）
- `frontend/` Vue 3 + Vite + TypeScript 面板（`vite-plugin-singlefile` 生成单 HTML）；`frontend/design/` 002 视觉基线静态稿、tokens、原生层规范与 10 张补充展示板
- `assets/icon.ico` 内嵌图标；`scripts/gen_icon.py` 生成脚本
- `scripts/check.ps1` 门禁；`scripts/mem.ps1` 进程树内存统计；`scripts/latency.ps1` 热键→快窗首帧延迟（默认窗口类 `FloatLiteQuick`）
- `DEV.md` 本地 dev 模式速查（启动、HMR、日志、停止）；`docs/shots/` 验收截图；`docs/decision-log.md`

## 一次会话一个切片

- 开工：在 `SLICES.md` 选一片 → 重写 `SPEC.md` 为这一片的一页纸（为什么 / 做什么 / 不做什么 / 验收与证据方式 / 涉及文件 / 风险）。
- 干活：只做 SPEC 里的事；遇到新坑先记 `TROUBLESHOOTING.md`。
- 收工：逐条验收并留证据 → 更新 `SPEC.md` 验收记录、`LOG.md`、`SLICES.md` → `git commit` + tag（如 `slice-001`）。`LOG.md` 记用时、结果、教训、遗留。

## 当前状态

切片 001（原生壳 + 可销毁面板骨架）、002（界面视觉设计，静态视觉基线）与 003（面板架构重构与启动/内存优化）均已完成，tag `slice-001` / `slice-002` / `slice-003`。002 的默认主题为瓷白松石（组件 02 + 配色 02），视觉稿在 `frontend/design/`，纯静态 HTML/CSS；2026-12-16 评审修订已落稿（20px 圆角窗口/输入区、去快捷 chips、加号菜单、AI 配置屏，5 屏 + 8 状态），2026-12-17 补充设计落稿（10 张展示板，应用图标改为双气泡，图集 21 图 / 27 链接）。003 已完成：WebView2 面板迁出为同 exe `--panel` 子进程（stdin/stdout 行 JSON 协议），原生 GDI 快窗（QW-1 加载 / QW-3 失败兜底，20px 圆角，实测首帧中位 2.5 ms）、隐藏 `TrySuspend` + 空闲 180 s（`--panel-idle-seconds`）后彻底销毁子进程、自定义协议加载内嵌前端、单实例唤醒、启动超时与失败重试/查看日志/退出兜底、前端骨架屏→空态；27 个单元测试，完整 `check.ps1` → `CHECK OK`。实测空闲壳 WS 10.89 MB / Private 1.64 MB，空闲销毁后 12.46 MB / 2.04 MB；打开面板仍以 WebView2 为主（WS 399.96 MB / Private 192.82 MB，未达 ≤80 MB 初始预算，保留 WebView2 方案，复评见 D016）。遗留：exe RT_ICON 嵌入、悬浮球仍为 001 蓝色三点。2026-12-18：004 前置完成（ISSUE-0005 页面就绪握手；ISSUE-0006/0007 位置/尺寸持久化与可缩放，最小 360×480 逻辑像素、最大工作区，D018）；用户确认 Q3 选项 1（密钥规则边界，D017）与 Q8 顺序；完整门禁 38 tests passed / `CHECK OK`。**下一片 004 = AI 对话**（Rust 原生引擎 + 轻量展示；实现待 Q3 配置屏字段确认）；感知/推理 worker 为 005，全系统划词为 006（排在 005 之后）。详见 `SLICES.md` / `SPEC.md` / `LOG.md`。
