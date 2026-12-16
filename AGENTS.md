# AGENTS.md · FloatLite

本仓库用“薄骨架 + 对话迭代”的轻流程开发。目标：Windows 10/11 上低内存、功能强的桌面常驻悬浮窗（类豆包悬浮窗，但常驻主体只有原生壳）。

## 硬规则

- 常驻进程只允许 **Rust + Win32 原生**。不得引入 Python / Node / Electron / Tauri 等常驻运行时。
- WebView2（wry）只属于面板（002 起迁至独立 `--panel` 子进程）：按需创建、短时挂起或空闲超时即彻底销毁；退出或超时后不得残留 `msedgewebview2` 或面板子进程。
- 密钥永远不进前端、仓库、日志；只存 Windows 凭据管理器，只在 Rust 里使用。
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
Start-Process .\target\release\floatlite.exe
& .\scripts\mem.ps1
```

注意：`frontend/dist/index.html` 被 `include_str!` 嵌入二进制，改前端后必须先 `pnpm --dir frontend build` 再 `cargo build`；`build.rs` 缺文件会直接报错。`check.ps1` 已把顺序串好。

## 目录地图

- `src/main.rs` 入口、消息循环、`State`、托盘菜单、全局热键、事件分发、退出
- `src/win.rs` wide/hinstance/register_class/error_box/load_icon、Event 与事件队列
- `src/orb.rs` 分层悬浮球（`UpdateLayeredWindow` 自绘）
- `src/panel.rs` 面板窗口 + wry WebView2 生命周期 + IPC
- `src/tray.rs` `Shell_NotifyIconW` 包装
- `frontend/` Vue 3 + Vite + TypeScript 面板（`vite-plugin-singlefile` 生成单 HTML）
- `assets/icon.ico` 内嵌图标；`scripts/gen_icon.py` 生成脚本
- `scripts/check.ps1` 门禁；`scripts/mem.ps1` 进程树内存统计
- `docs/shots/` 验收截图；`docs/decision-log.md`

## 一次会话一个切片

- 开工：在 `SLICES.md` 选一片 → 重写 `SPEC.md` 为这一片的一页纸（为什么 / 做什么 / 不做什么 / 验收与证据方式 / 涉及文件 / 风险）。
- 干活：只做 SPEC 里的事；遇到新坑先记 `TROUBLESHOOTING.md`。
- 收工：逐条验收并留证据 → 更新 `SPEC.md` 验收记录、`LOG.md`、`SLICES.md` → `git commit` + tag（如 `slice-001`）。`LOG.md` 记用时、结果、教训、遗留。

## 当前状态

切片 001（原生壳 + 可销毁面板骨架）已完成，tag `slice-001`。面板打开时的内存与启动延迟未达初始预算，已作为 002 的输入，见 `SLICES.md` / `LOG.md`。
