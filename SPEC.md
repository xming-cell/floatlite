# SPEC · 001 原生壳 + 可销毁面板（骨架）

## 一句话目标
证明“Rust 原生常驻壳 + 按需创建的 WebView2 面板 + 关闭即销毁 + JS↔Rust 桥接”这条路线在本机可运行、可测量、可复现，并把轻骨架流程落地到 floatlite。

## 为什么现在做
- 总目标（来自立项讨论）：做一个类似豆包悬浮窗的 Windows 桌面常驻悬浮窗；豆包使用悬浮窗时主体也在运行导致内存占用大，所以 floatlite 要“功能/性能强 + 内存占用低”。
- 001 只验证最贵的三个假设：① 常驻壳能保持个位数 MB 私有工作集；② 面板关闭后 WebView2 进程真的全部退出；③ Vue 面板能通过 wry IPC 与 Rust 互通。AI、OCR、安装器等一律推迟。

## 做完能演示什么
1. 启动 `target\release\floatlite.exe`：主屏工作区右下角出现蓝色聊天气泡悬浮球（无控制台窗口）。
2. 左键点悬浮球或按全局热键 `Ctrl+Shift+Space`：打开 420×600（逻辑像素，按系统 DPI 缩放）深色面板；面板标题栏可拖动；X / Esc / 热键可关闭。
3. 面板按钮“测试 Rust 桥接”：JS → Rust `ping` → JS `pong`，界面显示“Rust 桥接正常（JS → Rust → JS）”。
4. 悬浮球右键菜单：“打开面板”可用；“退出 FloatLite”退出且无进程残留。托盘图标已驻留。
5. 关闭面板后，`scripts/mem.ps1` 中该实例的 `webview2=0`。

## 验收（每条可观察，附证据）

| # | 验收项 | 结果 | 证据 |
|---|--------|------|------|
| 1 | 一键门禁通过（前端 install/typecheck/build、cargo fmt/clippy/test/release） | 通过，`CHECK OK`，退出码 0 | 见下方“验收记录” |
| 2 | 启动后悬浮球可见、位于主屏右下 | 通过 | [001-orb.png](docs/shots/001-orb.png) |
| 3 | 左键悬浮球打开面板；面板深色 UI 正常渲染 | 通过 | [001-panel.png](docs/shots/001-panel.png) |
| 4 | JS→Rust→JS 桥接正常 | 通过 | [001-ping.png](docs/shots/001-ping.png) |
| 5 | 右键菜单、打开面板、退出 | 通过 | [001-menu.png](docs/shots/001-menu.png)；退出后 `floatlite exited`、`floatlite is not running` |
| 6 | 热键开合面板 | 通过 | 热键关闭后 `webview2=0`、`panel_visible=True` 等实测输出（见 LOG） |
| 7 | 面板标题栏拖动 | 通过 | 面板矩形 (1780,592,2410,1492) → (1530,382,2160,1282) |
| 8 | 关闭面板后 WebView2 子进程归零，常驻壳内存回落 | 通过 | 5 次开合：每次关闭后 `webview2=0`；WorkingSet 3.41–3.54 MB，PrivateWorkingSet 1.15–1.51 MB（PrivateBytes 稳定在 ~36.1 MB） |
| 9 | 冷启动空闲内存预算：私有工作集 ≤15 MB | 通过 | 首次空闲：WorkingSet 11.26 MB / PrivateBytes 1.66 MB / PrivateWS 1.2 MB；5 次开合后 1.15–1.51 MB |
| 10 | 初始预算：热键到面板可见 ≤150 ms | **未达到** | 实测 4 次：1718 / 2047 / 1841 / 1336 ms（轮询 5 ms） |
| 11 | 初始预算：面板（含 WebView2）增量 ≤80 MB | **未达到** | 面板打开：7 进程（floatlite + 6 个 msedgewebview2），私有工作集合计 114.28 MB（单次采样），PrivateBytes 合计 188–221 MB，WorkingSet 合计 388–408 MB |

## 不做什么
- 不做 AI 对话、SSE 流式、API Key 管理（002/003 之后）。
- 不做截图/OCR/本地 ASR/LLM worker。
- 不做安装器、自动更新、软件内配置持久化、单实例保护、多显示器与负坐标处理。
- 不做本地化/主题切换/动效打磨。

## 涉及文件
- `src/main.rs`、`src/win.rs`、`src/orb.rs`、`src/panel.rs`、`src/tray.rs`、`build.rs`、`Cargo.toml`、`Cargo.lock`
- `frontend/`（`App.vue`、`main.ts`、`env.d.ts`、`index.html`、`tsconfig.json`、`vite.config.ts`、`package.json`、`pnpm-lock.yaml`）
- `assets/icon.ico`、`scripts/gen_icon.py`、`scripts/check.ps1`、`scripts/mem.ps1`
- `.gitignore`、`.gitattributes`、`.editorconfig`、`README.md`、`AGENTS.md`、`SLICES.md`、`SPEC.md`、`LOG.md`、`TROUBLESHOOTING.md`、`docs/decision-log.md`、`docs/shots/001-*.png`

## 实现要点
- 常驻壳仅 Rust + Win32，`#![windows_subsystem = "windows"]`；启动时 `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)`，主线程 STA（`CoInitializeEx`）。
- 隐藏控制窗口 `FloatLiteControl` 承接托盘回调；悬浮球 `FloatLiteOrb`；面板 `FloatLitePanel`。所有窗口回调只向全局 `VecDeque<Event>` 入队，主消息循环里由 `State::handle` 串行处理（避免嵌套消息泵重入）。
- 托盘 `Shell_NotifyIconW`（左键切换面板，右键弹出菜单“打开面板/退出 FloatLite”）；全局热键 `RegisterHotKey` id=1，`Ctrl+Shift+Space`（`MOD_NOREPEAT`）。
- 悬浮球：`WS_POPUP` + `WS_EX_TOPMOST|TOOLWINDOW|NOACTIVATE`；必须**先创建窗口，再用 SetWindowLongPtrW 加 `WS_EX_LAYERED`**，然后 `ShowWindow(SW_SHOWNOACTIVATE)` + `UpdateLayeredWindow`，且 `pptDst`/`pptSrc` 必须显式传 POINT（本机 Windows 11 build 26300 的坑，详见 TROUBLESHOOTING）。自绘 2x2 超采样蓝色渐变圆 + 白色聊天气泡 + 三点。
- 面板：逻辑 420×600，按球所在窗口 DPI 缩放；在悬浮球左侧留 12 逻辑像素，放不下改右侧，再夹进 `MonitorFromWindow(orb, MONITOR_DEFAULTTONEAREST)` 的工作区；`WS_POPUP|WS_CLIPCHILDREN`，`WS_EX_TOPMOST|WS_EX_TOOLWINDOW`；`WebViewBuilder::with_html(include_str!("../frontend/dist/index.html"))`；`WM_CLOSE` 入队 `ClosePanel`；`WM_DPICHANGED` 按建议矩形 SetWindowPos。
- IPC：前端 `window.ipc.postMessage(JSON.stringify({cmd}))`，Rust 解析 `cmd` 白名单 `close/ping/drag`；`ping` 用 `evaluate_script("window.__floatliteReceive && window.__floatliteReceive('pong')")` 回包；`drag` 用 `ReleaseCapture` + `SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, 0)` 进入系统移动循环（WebView2 子窗口盖住标题栏，原生 NCHITTEST 拖动不可达）。
- 关闭面板：`drop(self.panel.take())`（wry Drop 先 `controller.Close()` 再解挂父窗口子类；随后 `DestroyWindow(hwnd)`）→ `EmptyWorkingSet(GetCurrentProcess())` 修剪工作集。
- 前端：Vue 3 + TypeScript + Vite + `vite-plugin-singlefile`，`target: chrome110`，产物只有 `dist/index.html`；深色 UI，无外部资源/网络请求。
- 脚本：`check.ps1` 七步顺序门禁（超时失败、退出码汇总）；`mem.ps1` 以 `floatlite.exe` 为根递归收集子进程，打印每个进程与合计的 WorkingSetMB / PrivateMB；私有工作集用 `Get-CimInstance Win32_PerfFormattedData_PerfProc_Process` 的 `WorkingSetPrivate` 或 `Get-Counter "\Process(floatlite)\Working Set - Private"` 采样。

## 风险与未知（已知缺口）
1. **面板内存超预算**：打开后 6 个 WebView2 进程使合计私有工作集约 114 MB（PrivateBytes 188–221 MB，WorkingSet 388–408 MB），高于初始 ≤80 MB 目标；且宿主私有提交在关闭后仍保留 ~36 MB（工作集已修剪到 1–2.6 MB）。002 评估：WebView2 环境参数裁剪、独立 panel host 进程（关闭即杀，壳本体零残留）、或预创建换取延迟的取舍。
2. **热键到面板可见延迟超预算**：1.3–2.0 s（首次更慢），高于 ≤150 ms 目标。候选：先用原生占位窗/加载态立即出现，再等待 WebView2；或把 WebView2 创建挪到独立进程并行；需在 002 实测后定。
3. 只有主屏：`GetDpiForSystem`/`SPI_GETWORKAREA` 做初始定位，没有处理多显示器、负坐标、任务栏位置变化。
4. 无单实例保护：重复启动会出现多个托盘图标/悬浮球。
5. 托盘图标在 Win11 可能默认收进溢出区，未做“固定到任务栏”引导。
6. 前端开发模式（`pnpm dev`）无法直接拿到 `window.ipc`，桥接测试只在壳内可用（已在 UI 中提示）。

## 验收记录
- 2026-12-14：`powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\check.ps1` → 退出码 0，`CHECK OK`（前端 frozen install / typecheck / build、cargo fmt --check、clippy -D warnings、cargo test、release build 全部通过）。
- 2026-12-14：运行 `target\release\floatlite.exe` 实测：悬浮球可见（001-orb.png）；左键打开面板（001-panel.png）；“测试 Rust 桥接”显示“Rust 桥接正常（JS → Rust → JS）”（001-ping.png）；右键菜单显示并可用（001-menu.png）；菜单“退出 FloatLite”后进程消失、`mem.ps1` 报 `floatlite is not running`。
- 2026-12-14：5 次热键开合循环（每次打开 1.8 s、关闭 1.8 s 后采样）：每次关闭后 `closed_webview2=6` 是机器上其它 WebView2 进程（`mem.ps1` 的进程树口径为 `webview2=0`），`ws=3.41–3.54 MB`，`private=36.12–36.16 MB`，`private_ws=1.15–1.51 MB`；无增长趋势。
- 2026-12-14：面板打开时采样：`processes=7 webview2=6`，`working_set_total=388.34 MB`，`private_total=215.17 MB`，私有工作集合计 114.28 MB（floatlite 3 MB + 六个 msedgewebview2：52.1 / 1.61 / 35.83 / 6.36 / 3.0 / 12.38 MB）。4 次热键→面板可见：1718 / 2047 / 1841 / 1336 ms。
- 2026-12-14：提交并打 tag `slice-001`。

## 证据文件
- 截图：`docs/shots/001-orb.png`、`001-panel.png`、`001-ping.png`、`001-menu.png`
- 实测原始输出：见 `LOG.md` 的 001 条目
