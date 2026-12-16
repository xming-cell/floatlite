# 决策日志

> 只记不可逆或代价高的决策：决定、为什么、代价、何时重审。日常实现细节不记。
>
> 切片编号说明（2026-12-16）：原 002（面板架构重构与启动/内存优化）顺延为 003；002 现为界面视觉设计。历史条目中的“002”若指架构重构，请按现 003 理解（另见 D010）。

## D001 · 常驻原生壳 + 面板按需 WebView2

- 日期：2026-12-14
- 决定：常驻部分只用 Rust + Win32（托盘、悬浮球、热键、窗口管理）；面板用 wry + WebView2，按需创建、关闭即销毁。不使用 Electron / Tauri / Python 常驻。
- 为什么：用户要的是“类豆包悬浮窗但内存小”。常驻 WebView2 或 Electron 主进程会持续占用数十到数百 MB；而常驻 Win32 壳实测空闲私有工作集 1.2 MB。功能与性能靠轻壳 + 按需重界面 + 后续按需 worker 实现。
- 代价：面板每次打开要冷启动 WebView2（001 实测 1.3–2.0 s）；跨窗口能力（托盘/热键/悬浮球）全部要手写 Win32；面板关闭后宿主仍有 ~36 MB 私有提交（用工作集修剪把物理占用降到 1–2.6 MB）。
- 重审触发：002 如果证明按需 WebView2 的延迟/内存无法压到可接受范围，再评估“独立 panel host 进程”（关闭即杀，壳零残留）或换用更轻的 UI 技术。（**2026-12-15 已由 D008 细化并提前采纳进程外托管与挂起/超时销毁路线**）

## D002 · 面板前端 Vue 3 + Vite 单文件 HTML 内嵌

- 决定：Vue 3 + TypeScript + Vite + `vite-plugin-singlefile`，产物只有 `dist/index.html`，Rust 用 `include_str!` 嵌入；深色自绘 UI；不引入 UI 组件库/外部网络资源。
- 为什么：面板是本地 SPA，不需要 dev server 常驻；单文件嵌入让发布物就是一个 exe，无资源路径问题；不加组件库保持前端体积与依赖最小、内存可控（WebView2 渲染更简单）。
- 代价：改前端必须 `pnpm build` 后再 `cargo build`（`build.rs` 强制检查）；开发时不能直接 `pnpm dev` 调 IPC（桥接只在壳内可用）；以后要做 Markdown/代码块渲染需要再加依赖（003）。
- 重审触发：面板功能需要复杂路由/组件体系或前端依赖明显膨胀时。

## D003 · IPC 只走 wry 的 JSON postMessage + 主线程事件队列

- 决定：前端只发送 `{ cmd: 'close' | 'ping' | 'drag' }`；Rust 在 `with_ipc_handler` 里只用 `serde_json` 解析并白名单分发为 `Event`，推入全局 `VecDeque<Event>`；窗口回调从不直接改状态或创建/销毁窗口；主消息循环里 `State::handle` 串行处理。`ping` 用 `evaluate_script` 调 `window.__floatliteReceive('pong')`。
- 为什么：WebView2 的 IPC 与窗口消息都在 UI 线程，嵌套消息泵（如 TrackPopupMenu、移动窗口循环）期间重入修改 `State` 会崩溃或丢事件；队列化后只有主循环一处改状态，可验证（ping/pong）且协议容易扩展（后续 AI 流式用反向 evaluate_script 或事件通道）。
- 代价：`State` 只能由主循环碰；任意异步回调/worker 要回到这个线程；前端需自己挂接收回调（`window.__floatliteReceive`）。
- 重审触发：引入后台线程/worker 通道（ASR/LLM）时，需扩展成有 ID 的请求-响应协议。

## D004 · 悬浮球用分层窗口自绘；ULW 的两个本机坑（必须遵守）

- 决定：悬浮球 `WS_POPUP` + `WS_EX_TOPMOST|TOOLWINDOW|NOACTIVATE`，自绘 2x2 超采样蓝色渐变圆+白气泡+三点，用 `UpdateLayeredWindow` 上屏。**不要**在 `CreateWindowExW` 时带 `WS_EX_LAYERED`；创建后用 `SetWindowLongPtrW(GWL_EXSTYLE, ex | WS_EX_LAYERED)` 添加；`UpdateLayeredWindow` 必须显式传 `pptDst`（窗口 rect）和 `pptSrc`（0,0）。
- 为什么：本机 Windows 11 build 26300 实测，创建时带 `WS_EX_LAYERED` 或 ULW 传 NULL 点时，函数返回 True(err=0) 但窗口内容完全不上屏且不参与命中测试（对照实验见改动前历史；WinForms 的 AllowTransparency 走 LWA_ALPHA，不能作为 ULW 参照）。此结论是排障后唯一能稳定上屏的组合，属于平台相关约束。
- 代价：依赖特定调用顺序，重写/重构 orb.rs 时容易踩回；DPI 变化要重算像素并重传 dst/k。
- 重审触发：如果目标系统/Windows build 变了出现不一致，先用最小复现对照这两个条件。

## D005 · 面板关闭后主动 EmptyWorkingSet；私有提交 ~36 MB 暂接受

- 决定：`close_panel` 里 drop 面板（wry Drop 会关闭 WebView2 控制器并销毁窗口）后调用 `EmptyWorkingSet(GetCurrentProcess())`；接受宿主 PrivateBytes 仍约 36 MB，工作集回到 1–2.6 MB。
- 为什么：drop 后 `msedgewebview2` 子进程已全部退出，但宿主堆的页面留在工作集（实测 WorkingSet ~64 MB / PrivateWS ~26.7 MB，等 5 s 不回落）。`EmptyWorkingSet` 把页面挪到备用列表，内存压力下可回收，符合“常驻空闲私有工作集 ≤15 MB”的原始预算；5 次开合无增长。
- 代价：PrivateBytes 在任务管理器的“提交大小”里仍显示 ~36 MB；这是把“内存占用”定义为私有工作集的口径，需在 002 评估是否通过独立 panel host 进程彻底归零。
- 重审触发：002 的独立 host 进程方案、或有人以 PrivateBytes 作为验收口径时。（**2026-12-15 已由 D008 决定在 002 改为独立 `--panel` 子进程以彻底消除宿主 PrivateBytes 残留**）

## D006 · 工具链、构建 profile 与锁文件

- 决定：Rust 2021 edition，release profile `opt-level="s"`、`lto="thin"`、`codegen-units=1`、`panic="abort"`、`strip=true`；依赖 `wry 0.58.2`、`windows 0.101.0`、`serde_json 1.0.157`、`raw-window-handle 0.6.2`；前端用 pnpm 锁文件；`Cargo.lock` 与 `pnpm-lock.yaml` 都提交。`scripts/check.ps1` 是唯一门禁。
- 为什么：单 exe 体积小、常驻进程内存低；锁文件保证可复现；门禁把“前端构建 → Rust 检查/测试/发布构建”串成一条命令，收工必须跑。
- 代价：Windows-only 依赖（Windows API 直接调用）；每次检查要重新 install/build，较耗时；无 CI。
- 重审触发：需要跨平台、或团队多人协作/发布流水线化（升级重骨架条件）。

## D007 · 初版只支持主屏、无单实例、无持久化

- 决定：001 只按系统 DPI 和主屏工作区摆放悬浮球；不做多显示器、单实例保护、配置持久化；托盘/悬浮球位置不记忆。
- 为什么：先把“能常驻、能开关、内存可测”的主链路打通，保持切片最小；这些都不影响核心架构，可后续平滑加入。
- 代价：重复启动会有多个悬浮球；多屏/负坐标场景可能定位错误；重启后悬浮球回右下角。
- 重审触发：真实使用出现重复启动/多屏需求时，作为独立小切片补上。

## D008 · 进程外面板（`--panel`）、原生快窗占位、短时挂起与算力下沉

- 日期：2026-12-15
- 决定：
  1. **面板与常驻壳进程隔离**：面板不再在常驻 `floatlite.exe` 内创建 WebView2，而是由同 exe 以 `floatlite.exe --panel` 模式拉起独立子进程承载 WebView2（通过 Named Pipe / 标准流与常驻壳 IPC）。
  2. **原生快窗占位**：热键/点击后由常驻原生壳在 ≤150 ms 内先弹出 Win32 原生外壳/即时输入占位，不等待 WebView2 冷启动阻塞交互。
  3. **短时挂起保活 + 空闲超时彻底销毁**：用户关闭面板时，先隐藏并尝试挂起（`TrySuspend`）+ 修剪工作集，使高频追问可 ≤50 ms 恢复且不丢现场；空闲超过阈值（如 3–5 分钟）由常驻壳终止 `--panel` 子进程，彻底归零 WebView2 进程与内存残留（并提供“关闭即立即销毁”的配置余地）。
  4. **算力与状态全下沉 Rust（Dumb View 原则）**：后续 AI 网络/SSE 解析、对话状态存储、凭据管理、截图（WGC/DXGI）、OCR（`Windows.Media.Ocr`）与本地推理 Worker 均放在 Rust 原生层或独立按需子进程执行，WebView2/Vue 只负责轻量界面展示。
- 为什么：001 实测证明 Rust + Win32 常驻壳空闲私有工作集仅 1.2 MB，但把 WebView2 放在常驻进程内部会留下 ~36 MB 私有提交，且每次冷启动 Chromium 需 1.3–2.0 s、打开内存 ~114 MB。拆分进程可彻底洁净常驻壳；原生快窗 + 短时挂起可解决响应延迟与状态丢失；算力下沉 Rust 则兼顾低内存与高性能。
- 代价：引入主壳与 `--panel` 子进程间 IPC 协议与生命周期管理（防孤儿进程/崩溃恢复）；打开面板期间仍存在 WebView2 自身的 80–115 MB 多进程开销。
- 重审触发：若 002 实测 WebView2 参数裁剪后“打开状态内存”仍不可接受，或用户明确要求纯离线极简 UI，则评估将面板替换为 Rust 原生 GPU UI（如 `gpui` / `egui` / `iced` / `slint` 或 `Win32 + Direct2D`）。

## D009 · 002 前置：可调试性、分层与门禁参数化

- 日期：2026-12-16
- 决定：
  1. **前端开发模式**：Vite 固定 `127.0.0.1:5173`；debug 构建支持 `--dev-url`（仅 loopback http）和 `--devtools`，release 构建拒绝；默认仍用 `include_str!` 内嵌单文件 HTML。
  2. **日志**：加 `log` 门面 + 自写文件 logger，默认写 `%LOCALAPPDATA%\FloatLite\logs\floatlite.log`（`--log-file` 可覆盖）；只记录阶段、耗时与 IPC 命令名，不记录原始内容/密钥。
  3. **分层**：不拆多 crate，保留单二进制；`src/lib.rs` + 薄 `src/main.rs`，模块分为 `app`（事件循环/State）、`core`（geometry/layout/ipc 纯函数）、`platform`（win/tray）、`ui`（orb/panel）、`cli`、`events`、`logging`；纯函数加单元测试。
  4. **门禁**：`check.ps1` 加 `-SkipInstall/-FrontendOnly/-RustOnly/-Fast`；新增 `latency.ps1`（键盘注入或 `-Direct` 投递 WM_HOTKEY，测热键→面板可见，默认阈值 150 ms）。
- 为什么：开发时每次改前端都重编 exe、看不到运行日志、以及延迟只能靠人工截图估算，都会拖慢 002 的迭代和证据记录；分层把 Win32 细节与可单测纯逻辑隔离，降低重构风险。
- 代价：多维护一个 Vite dev server 流程；日志写文件有少量 IO；`--dev-url` 需要实测 IPC 可用性（已验证）。
- 重审触发：需要跨平台前端预览或多人协作时，再评估更正式的前端工程化/CI；若日志量影响性能，改为异步缓冲写。

## D010 · 切片重排：002 改为界面视觉设计，原 002–004 顺延

- 日期：2026-12-16
- 决定：把界面视觉设计前置为 002；原 002（面板架构重构与启动/内存优化）→ 003，原 003（AI 对话）→ 004，原 004（截图/OCR/ASR/LLM worker）→ 005。视觉片的主稿推荐为仓库内静态 HTML/CSS（`frontend/design/`，Vite 预览），Figma 只作灵感板；若用户坚持 Figma，则定稿后转 HTML/tokens 落库。
- 为什么：用户希望先确定视觉方向与基础元素（字距、颜色、Logo 等），避免功能与 UI 结构定死后返工；dev 模式已可用，样式迭代无需重编 exe；视觉片不改 Rust，与 003 的架构改造解耦。
- 代价：热键延迟/内存优化（原 002）晚一片进行，当前 1.0–1.5 s 的冷启动延迟与 ~114 MB 打开内存继续存在。
- 重审触发：若视觉设计拖慢核心体验交付，或 003 的面板架构定型后发现视觉约束冲突，再调整顺序；历史文档里的 002 指旧编号时以本决定为准。

## D011 · 002 视觉基线：组件先行，默认主题瓷白松石

- 日期：2026-12-16
- 决定：
  1. 首轮 3 个 420×600 方向稿（极光 / 宣纸 / 终端）废弃，改为组件先行：先产出四套组件（每套 13 件组件卡）+ 配色研究稿供用户选择，再按选定方向落界面。
  2. 经用户评审，选择 `sheet-02.html` **瓷白松石**（组件 02 + 配色 02）为默认主题；`sheet-01` 精密仪器、`sheet-03` 墨绿黄铜、`sheet-04` 瑞士红白只作后续扩展主题，本片不实现切换。
  3. 视觉稿采用仓库内静态 HTML/CSS（`frontend/design/`）：`tokens.css` 为面向产品的唯一原始色值源，`kit.css` / `board.css` 提供组件与展示板样式；4 张 420×600 主稿、7 状态展示板、原生层规范（Logo / 托盘 / 悬浮球 / 003 快窗边界）作为 003/004 按稿施工的基线。研究稿 `sheet-01..04.html` 作为选型历史保留各自主题变量。
- 为什么：用户反馈首轮方向稿“一眼像 AI 做的、廉价”，颜色不是主要矛盾，应按组件设计先行评审；四套研究稿均获认可后选定 02。先定选型与 tokens 可避免后续功能完成后返工；默认保持单一主题、不动 001 实现，符合本片最小改动边界。
- 代价：当前 exe 仍是 001 的深色界面与蓝色三点悬浮球，落地前与视觉基线不一致；扩展主题不实现切换；静态稿与未来实现需人工对稿防漂移。
- 重审触发：003 快窗或 004 真实界面落地时发现布局/组件约束与 WebView2/原生层冲突，或需要真正实现多主题时。
