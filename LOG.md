# LOG

> 切片编号说明（2026-12-16）：原 002（面板架构重构与启动/内存优化）现为 003；002 现为界面视觉设计。历史条目中的“002”若指架构重构，按现 003 理解（见 `SLICES.md` / `docs/decision-log.md` D010）。

## 2026-12-14 · 001 · 原生壳 + 可销毁面板（骨架）

- 用时：约 2 小时（含分层窗口排障）
- 结果：完成，tag `slice-001`。
- 交付：
  - Rust 常驻壳：`src/main.rs`、`win.rs`、`orb.rs`、`panel.rs`、`tray.rs`；托盘、悬浮球（拖动/左键开合/右键菜单）、全局热键 `Ctrl+Shift+Space`、菜单退出；
  - 面板：逻辑 420×600，按 DPI 缩放，定位并夹紧到工作区；`wry 0.58.2` + WebView2 内嵌单文件 HTML；X / Esc / 热键关闭即销毁；
  - IPC：`close` / `ping` / `drag`；`ping` 往返显示“Rust 桥接正常（JS → Rust → JS）”；
  - 前端 Vue 3 + Vite + TS（`vite-plugin-singlefile` 单文件 HTML）；`scripts/check.ps1` 七步门禁、`scripts/mem.ps1` 进程树内存统计；`assets/icon.ico` 内嵌；
  - 仓库文档：`AGENTS.md` / `SPEC.md` / `SLICES.md` / `README.md` / `TROUBLESHOOTING.md` / `docs/decision-log.md`，验收截图 `docs/shots/001-*.png`。

### 实测证据
- 门禁：`powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\check.ps1` → 退出码 0，`CHECK OK`（前端 frozen install / typecheck / build、cargo fmt --check、clippy -D warnings、cargo test 0 tests、release build 成功）。
- 启动空闲：`processes=1 webview2=0 working_set_total=11.26 MB private_total=1.66 MB`；`private_ws=1.2 MB`。
- 交互：左键悬浮球打开面板（可见，rect (1780,592,2410,1492)）；面板 X 关闭后恢复空闲且 `webview2=0`；标题栏拖动 (1780,592,2410,1492) → (1530,382,2160,1282)；右键菜单见 001-menu.png，“打开面板”可用，“退出 FloatLite”后 `floatlite exited` / `floatlite is not running`。
- 5 次热键开合循环：每次关闭后 `ws=3.41–3.54 MB`、`private=36.12–36.16 MB`、`private_ws=1.15–1.51 MB`（`mem.ps1` 显示 `webview2=0`），无增长趋势。
- 打开面板采样（1 次）：`processes=7 webview2=6 working_set_total=388.34 MB private_total=215.17 MB`；私有工作集逐进程：floatlite 3.0、msedgewebview2 52.1 / 1.61 / 35.83 / 6.36 / 3.0 / 12.38，合计 114.28 MB。（另一次采样 private_total=188.48 MB，working_set_total=408.4 MB。）
- 热键→面板可见（5 ms 轮询，4 次）：1718 / 2047 / 1841 / 1336 ms。

### 教训 / 新坑（已写 TROUBLESHOOTING）
1. **Windows 11 build 26300 上的分层窗口**：`CreateWindowExW` 时直接带 `WS_EX_LAYERED`，之后 `UpdateLayeredWindow` 返回 True(err=0) 但内容不上屏且不参与命中测试；改为创建后 `SetWindowLongPtrW(GWL_EXSTYLE, ex | WS_EX_LAYERED)` 才正常。并且 ULW 的 `pptDst` / `pptSrc` 传 NULL 同样“成功但不上屏”，必须显式传 POINT。
2. **关闭 WebView2 后宿主内存不回落**：wry Drop 后 `msedgewebview2` 进程退出，但宿主 WorkingSet 仍 ~64 MB、PrivateBytes ~36 MB；在 `close_panel` 里 `drop(panel)` 后调 `EmptyWorkingSet(GetCurrentProcess())`，WorkingSet 回到 3.4–8.2 MB、私有工作集 1.15–2.64 MB。PrivateBytes 仍 ~36 MB（已释放页面留在提交/备用列表），列为 002 评估项。
3. **面板内存与启动延迟均未达初始预算**：私有 WS 114.28 MB（vs ≤80 MB）、热键→可见 1.3–2.0 s（vs ≤150 ms）；作为 002 的主要输入，不在 001 里偷偷放宽口径。
4. **PowerShell 5.1 中文脚本**必须 UTF-8 with BOM，否则报“字符串缺少终止符”；脚本文件已按 BOM 存。另外含 `cargo` 的 PS 管道里 stderr 的 “Compiling …” 可能触发 NativeCommandError 让退出码变 1，判定构建请认最终 `Finished` 与 `check.ps1` 的 `CHECK OK`。
5. 用 PowerShell 直接观测窗口时要先 `SetProcessDpiAwarenessContext(-4)`，否则 `GetWindowRect` 拿到的是虚拟化的逻辑坐标（96 DPI），不是物理坐标（本机 144 DPI）。
6. `window.ipc` 只在壳内存在；`pnpm dev` 里点击“测试 Rust 桥接”会显示“当前环境没有 IPC 通道”，属预期。

### 遗留
- 002：面板启动延迟、面板内存、host 关闭后 ~36 MB 私有提交。
- 003：AI 对话（SSE、凭据管理器）。
- 004：截图/OCR/本地 ASR / LLM 按需 worker。
- 无单实例保护；仅主屏定位；托盘图标在 Win11 可能收进溢出区。

## 2026-12-15 · 架构复盘与计划修订（002 前置）

- 起因：复盘 001 实测结果（空闲私有 WS 1.2 MB 达标，但热键→面板可见 1.3–2.0 s、打开私有 WS 114.28 MB、关闭后宿主 PrivateBytes 仍约 36 MB），重新评估“低内存 + 高性能”共存路线。
- 结论：保留 Rust + Win32 原生常驻壳与按需 Worker 的主方向，明确后续升级路线（写入 `docs/decision-log.md` D008 与 `SLICES.md`）：
  1. **面板进程外托管**：将 WebView2 迁出常驻进程，改为 `floatlite.exe --panel` 独立子进程，彻底消除宿主 ~36 MB `PrivateBytes` 残留；
  2. **原生快窗 + 短时挂起/超时销毁**：热键先 ≤150 ms 弹原生占位窗，面板关闭先隐藏挂起（`TrySuspend` + 修剪工作集，实现高频 ≤50 ms 秒开），空闲超时再彻底杀掉子进程；
  3. **算力下沉 Rust**：AI 对话状态/SSE/凭据、WGC/DXGI 截图、`Windows.Media.Ocr`、按需 ASR/LLM Worker 全部留在 Rust 原生层或短命子进程，WebView2 只当轻量显示器；
  4. **备选兜底**：若 002 实测开启内存仍超目标，再评估切换 Rust 原生 GPU UI 替代 WebView2。

## 2026-12-16 · 002 前置 · 工具链与分层改造

- 用时：约 1.5 小时（含 dev 模式、延迟实测）
- 结果：完成；不是切片，未打 tag。
- 交付：
  - 门禁参数化：`scripts/check.ps1` 支持 `-SkipInstall/-FrontendOnly/-RustOnly/-Fast`（输出 `CHECK OK` / `FRONTEND OK` / `RUST OK` / `FAST OK`）；新增 `scripts/latency.ps1`（`-Iterations/-ThresholdMs/-Exe/-TimeoutMs/-Direct/-Json`，退出码 0/1，默认阈值 150 ms）。
  - 开发模式：Vite `127.0.0.1:5173`；debug 构建 `--dev-url` / `--devtools`，release 构建拒绝；`window.ipc` 在 dev URL 下可用，HMR 生效。
  - 文件日志：`log` + 自写 logger，默认 `%LOCALAPPDATA%\FloatLite\logs\floatlite.log`（`--log-file` 可覆盖）；记录启动阶段、热键、面板创建/显示/关闭、IPC 命令名。
  - 分层：`src/lib.rs` + 薄 `src/main.rs`；`app.rs`（原 main 的事件循环/State）、`cli.rs`、`events.rs`、`logging.rs`、`core/{geometry,layout,ipc}.rs`、`platform/{win,tray}.rs`、`ui/{orb,panel}.rs`；纯函数加单元测试。

### 实测证据
- 完整门禁：`powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\check.ps1` → 退出码 0，`CHECK OK`；`cargo test` 18 passed、0 failed；`cargo clippy --all-targets -- -D warnings` 通过。
- 参数变体：`-SkipInstall -Fast` → `FAST OK`；`-SkipInstall -FrontendOnly` → `FRONTEND OK`；`-SkipInstall -RustOnly -Fast` → `FAST OK`；`-FrontendOnly -RustOnly` → 退出码 2。
- 延迟（release，`latency.ps1`）：hotkey 5 次 997.6 / 1217.5 / 1248.1 / 1183.7 / 1126.7 ms，first 997.6、median 1183.7、p90 1248.1，threshold 150 → `LATENCY FAILED`、退出码 1，`floatlite` 残留 0；`-Direct -Json` 2 次 [1886.3, 1832.4]，median 1859.4，失败。仍作为 002 的输入。
- dev 模式：Vite HTTP 200；debug exe `--dev-url http://127.0.0.1:5173/`，日志 `panel: creating window (630x900 at 1780,592)`、`loading dev url ...`、`webview ready 2170 ms`、`shown 2197 ms`；点击“测试 Rust 桥接”后日志 `ipc: Ping`，界面显示“Rust 桥接正常（JS → Rust → JS）”；改 `frontend/src/App.vue` 文案保存后约 2 s 面板更新（HMR），已还原；测试后进程与 Vite 后台已停止。
- `--devtools`：debug exe 启动后热键，EnumWindows 找到 `DevTools - about:blank` 窗口；进程已杀。
- release 拒绝 `--dev-url`：日志 `ERROR fatal: release 构建不支持 --dev-url（仅 debug 构建可用）`，错误框关闭后进程退出。

### 教训 / 新坑（已写 TROUBLESHOOTING）
1. `log` 0.4 的 `set_boxed_logger` 需要显式开启 `std` feature：`log = { version = "0.4.35", features = ["std"] }`。
2. PowerShell 调 `PostThreadMessageW` 时 `wParam` 若签名成 `UIntPtr`，传整数会报无法从 Int32 转换；改用 `uint` 参数并传 `[uint32]$HOTKEY_ID`。
3. 即使走 `--dev-url`，`build.rs` / `include_str!` 仍要求 `frontend/dist/index.html` 存在；dev 前先 build 一次。
4. VSCode Live Server 不能编译 Vue SFC/TS；浏览器里没有 `window.ipc`，要用 Vite dev server + 壳的 `--dev-url`。

### 遗留
- 002 主切片尚未开工：热键→可见 ~1.0–1.5 s、打开面板内存、宿主关闭后 ~36 MB 私有提交仍待解决（见 `SLICES.md` / `SPEC.md`）。
- 用户提出下一步希望尽早设计前端样式（尚未开始）。

## 2026-12-16 · 计划调整 · 002 = 界面视觉设计

- 用户决定把界面视觉设计前置为 002，原 002/003/004 顺延为 003/004/005；理由是尽早定视觉方向与基础元素（字距/颜色/Logo），避免后续功能做完再返工。
- 新增 `DEV.md`：dev 模式的启动/查看/日志/停止速查（给用户脱离对话后自用）。
- `SLICES.md` 重排编号并写清原→新映射；`SPEC.md` 重写为 002 视觉设计一页纸（主稿形式待用户确认：推荐仓库内静态 HTML，Figma 可选作灵感板）；`README.md` / `AGENTS.md` 更新当前状态与引用；`docs/decision-log.md` 加 D010 与编号说明。
- 门禁：完整 `scripts/check.ps1` 退出 0，输出 `CHECK OK`（文档改动后复跑确认；18 个单元测试通过，release 构建 6.34 s）。
- 代码无改动；视觉稿尚未开始，等待用户确认主稿工具与方向。
