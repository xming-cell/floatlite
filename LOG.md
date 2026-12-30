# LOG

> 切片编号说明（2026-12-16）：原 002（面板架构重构与启动/内存优化）现为 003；002 现为界面视觉设计。历史条目中的“002”若指架构重构，按现 003 理解（见 `SLICES.md` / `docs/decision-log.md` D010）。
>
> 文档入口说明（2026-12-24）：原 `SLICES.md` 已拆为 `SLICES/<编号>.md`，原 `SPEC.md` 并入 `SLICES/012.md`；本文件历史条目中的 `SLICES.md` / `SPEC.md` 为旧路径。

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

## 2026-12-16 · 002 · 界面视觉设计（视觉基线 + 静态稿）

- 用时：约 6 小时（含首轮方向稿返工、组件稿评审、界面稿生成修复与验证）
- 结果：完成，tag `slice-002`。
- 选型：四套组件/配色研究稿（精密仪器 / 瓷白松石 / 墨绿黄铜 / 瑞士红白）经用户评审，选择 **组件 02 + 配色 02 = 瓷白松石** 为默认主题；01/03/04 保留为后续扩展主题，本片不实现切换。
- 交付：
  - `frontend/design/tokens.css`：默认主题 tokens（颜色 / 字号 / 行高 / 字距 / 字重 / 间距 / 尺寸 / 圆角 / 阴影 / 动效 / `--demo-*`），面向产品的唯一原始色值来源；
  - `kit.css`（组件样式）、`board.css`（1380 展示板）、`sheet-01..04.html`（13 件组件 + 7 色色板研究稿）；
  - 4 张 420×600 主稿：`screens/empty.html` / `chat.html` / `history.html` / `settings.html`；`screens/states.html`（7 状态：加载、流式、错误重试、复制成功、清空确认、005 附件预留、历史为空）；`screens/native.html`（主标识构造、尺寸与锁定组合、托盘、悬浮球 64、003 快窗边界、Do/Don't）；
  - 最终图集 `frontend/design/index.html` 与说明 `frontend/design/README.md`；
  - 验收截图 `docs/shots/002-overview.png`、`002-screen-*.png`、`002-states.png`、`002-native.png`、`002-components-01..04.png`、`002-component-compare.png`，以及 `frontend/design/preview/` 缩略图；删除未采用的首轮 `a/b/c.html` 方向稿、`002-direction-*.png`、`002-compare.png` 与旧重复预览，保留四套组件研究稿。
- 实测证据：
  - Vite + Edge headless CDP：4 张主稿 `innerWidth/Height=420/600`、`scrollWidth/Height=420/600`、无越界、0 控制台错误；`states.html` 1380×1711、`native.html` 1380×1105，无横向溢出、0 错误；
  - `index.html` 在 1440 宽实测 1440×2247，10 张预览图全部加载（`naturalWidth > 0`），15 个链接可用，0 控制台错误、无失败请求；
  - 原始色值只存在于 `tokens.css` 与四张 `sheet-0N.html`（选型历史）；其余静态页仅引用变量；
  - 未改 `src/`、`frontend/src/`、`Cargo.toml`；完整 `scripts/check.ps1` → 退出码 0、`CHECK OK`（前端 typecheck/build、cargo fmt/clippy、18 tests passed、release build 成功）。
- 教训 / 新坑（已写 TROUBLESHOOTING）：
  1. 首轮“同骨架换皮”的方向稿被用户否为 AI 味/廉价；先做组件与配色、再选界面。用户真实选择的是 `sheet-02.html`（文件名排序第二张，不是图集第一张）；
  2. 静态页生成时内联 `<style>` 被逐字符拆行，导致设置页样式失效、展示板高度爆炸（7111/9901）；去掉 `<style>` 内 CR/LF 修复；生成后必须看渲染尺寸与行数；
  3. 图集截图初期缩略图 `naturalWidth=0`（preview 文件名多前缀）与 4 屏被裁切（`<img>` 固定 height 且缺 `height:auto`）；均已修复；
  4. `tokens.css` 补了 `--sp-18`；图片样式需写 `width:100%; height:auto; aspect-ratio` 才不被属性中的 height 撑坏。
- 遗留：
  - 001 当前悬浮球仍是蓝色渐变三点、托盘 ico 未换；新悬浮球/托盘按规范另立任务或并入 003 收口；
  - 多会话、设置持久化、开关行为、清空历史等仅视觉提案，待 004；005 附件/OCR/ASR 仅状态板预留；
  - 003 快窗仅有视觉边界规范，延迟/内存目标仍待 003 实测；扩展主题 01/03/04 未实现切换。

## 2026-12-16/17 · 002 评审修订（圆角、加号菜单与 AI 配置）

- 用时：约 2 小时（2026-12-16 晚评审反馈，2026-12-17 凌晨收尾）
- 结果：完成；作为 002 的评审修订提交，不移动已推送的 `slice-002` tag。
- 用户反馈（5 项）：①界面边缘太尖，要像豆包一样有圆角；②删除空态“整理待办 / 翻译 / 润色”；③输入框点击后蓝色焦点边框穿模；④缺少配置 AI 的界面；⑤左下链接按钮改为豆包式加号，展开保留“上传文件”和“截图”。
- 交付：
  - `tokens.css`：圆角整体加大，新增 `--r-window: 20px`、`--r-composer: 20px`、`--shadow-window`、`--demo-window-backdrop`；
  - `kit.css`：`.panel` 加 20px 圆角/描边/阴影；输入框 `:focus-visible` 显式去 outline，焦点环交给 `.composer:focus-within` 与 input 自身；新增加号菜单、设置/AI 共享卡片与表单样式；
  - `empty.html` / `chat.html` / `states.html`：删除快捷 chips；纸回形针改为 `<details class="plus-menu">` 加号菜单（上传文件或图片 / 截图提问）；`states.html` 新增 S8 展开态；
  - `screens/ai.html`（新建，420×600）：从设置“AI 配置”进入；接口类型/地址/模型、Windows 凭据管理器状态、设置密钥入口、测试连接/保存；无明文密钥输入框；
  - `screens/native.html`：快窗边界同步 20px 窗口圆角；`index.html` 改为 5 列 5 屏（新增 AI 配置卡）与 8 状态；`README.md` 同步清单与验证结果。
- 实测证据（Vite 127.0.0.1:5173 + Edge headless CDP）：
  - 5 张主稿（empty/chat/history/settings/ai）`innerWidth/Height=420/600`、`scrollWidth/Height=420/600`、无越界、0 控制台错误；
  - `states.html` 1380×1719（8 状态）、`native.html` 1380×1105，无横向溢出、0 错误；
  - `index.html` 1440×2165，11 张预览图全部加载（`naturalWidth > 0`），16 个链接可用，失败请求 0、控制台错误 0；
  - 原始色值仅存在于 `tokens.css` 与四张 `sheet-0N.html`；未改 `src/`、`frontend/src/`、`Cargo.toml`；完整 `scripts/check.ps1` → 退出码 0、`CHECK OK`（前端 68.65 kB，18 tests passed，release build 7.26 s）。
- 教训 / 新坑（已写 TROUBLESHOOTING）：
  1. `.panel :focus-visible`（0,2,0）压过 `.composer-input` 的 `outline: 0`（0,1,0），导致 textarea 自身画出方形蓝框；需用更高特异度规则去掉输入元素的 outline；
  2. 设置页增加 AI 入口后内容超出一屏（`scrollHeight 540 / clientHeight 526`），把 `.settings-body` gap 从 14 → 8 后完整显示；
  3. 批量把 `.grid-4` 替换为 `.grid-5` 只改了 CSS 选择器，HTML 的 `class="grid-4"` 没改，卡片退化成单列、图集高度达 10497；补改 class 后 1440×2165。
- 遗留：
  - AI 配置的供应商/协议、连接测试、保存与密钥设置流程留给 004；密钥必须由 Rust 侧通过 Windows 凭据管理器处理，面板不接收明文；
  - 加号菜单为静态 `details` 演示，上传/截图功能留给 004/005；
  - 001 悬浮球/托盘与新视觉仍未落地，扩展主题切换未实现。

## 2026-12-17 · 002 评审修订（桌面 / 应用图标）

- 用时：约 30 分钟
- 结果：完成；作为 002 的后续评审修订，不移动已推送的 `slice-002` tag。
- 用户反馈（第 6 项）：桌面图标还没有设计（旧图标为蓝渐变圆 + 白气泡 + 三颗蓝点）。
- 交付：
  - `scripts/gen_icon.py` 重写：9 档尺寸（16/20/24/32/40/48/64/128/256）、16–128 写 32bpp DIB、256 写 PNG、16x 超采样后 LANCZOS；扁平松石圆角方块 + 白色气泡，≤16 去透明边距、其余约 4% 留白；生成 `assets/icon.ico`（118657 bytes / 9 entries）与 `frontend/design/preview/app-icon/{16..256}.png`；
  - `frontend/design/screens/native.html` 新增 07 桌面 / 应用图标卡：128 预览 + 16–64 真实尺寸 + 6 项 facts + 桌面 48 / 开始菜单 32 / 任务栏 24 场景；更新 Do/Don't、header 与 footer；
  - `.mark` 气泡比例统一为 16/24：`kit.css`、`sheet-02.html`、`index.html`、`native.html`；
  - 重新生成 5 张主稿、states、native、sheet-02 预览、`index.html` 图集与 `docs/shots/002-*` 证据；同步 `README.md`、`frontend/design/README.md`、`SPEC.md`、`SLICES.md`、`docs/decision-log.md`（D013）、`TROUBLESHOOTING.md`。
- 实测证据：
  - `assets/icon.ico` 9 entries，尺寸 16–256；重跑 `gen_icon.py` 后 SHA-256 均为 `6812652a94fac607a91caf33f24e9a6e62e26e5872864c9d0bec078ff1243225`；
  - Edge headless CDP（file://）：5 张主稿 420×600、`native.html` 1380×1483、`states.html` 1380×1719、`sheet-02.html` 1380×1108、`index.html` 1440×2165，11 张图片全部加载、16 个链接、0 脚本、控制台错误 0；
  - 完整 `scripts/check.ps1` → 退出码 0、`CHECK OK`（前端 dist 68.65 kB / gzip 27.53 kB，18 tests passed，release 构建 9.29 s）；未改 `src/`、`frontend/src/`、`Cargo.toml`。
- 教训 / 新坑（已写 TROUBLESHOOTING）：
  1. `.mark` 内部 SVG 之前固定 11px，22px tile 下气泡只有约 1/3，不符合 16/24 构造；改为 SVG 填满容器后才与图标一致；
  2. `target/release/floatlite.exe` 无 RT_ICON，且当前环境无 rc.exe；新 ICO 只被运行时窗口 / 托盘的 `include_bytes!` 使用，exe 文件图标仍待 003 构建资源步骤；
  3. 应用图标由本地 Pillow 生成（系统 python 无 Pillow，用打包 python）；不要依赖外网或新增运行时。
- 遗留：
  - exe 自身图标资源 / 桌面与开始菜单快捷方式留给 003 或独立小任务；
  - 001 悬浮球仍为蓝色三点，未改 Rust；扩展主题切换未实现。

## 2026-12-17 · 002 补充设计（划词 / 边界状态 / 双气泡图标 / 006 排期）

- 用时：约 2 小时（10 张展示板、图标候选与重画、截图与 CDP 验证；图标外观修订沿用本条）
- 结果：完成；作为 002 的后续提交，不移动已推送的 `slice-002` tag。
- 补充范围：用户要求补齐 002 的视觉缺口——划词工具条与追问卡片、Markdown/消息操作、输入与附件、错误与反馈、历史搜索与管理、设置扩展、首次引导、托盘/悬浮球菜单、003 快窗首帧、应用图标实验室；并同意将“全系统划词”列为 006（排在 005 之后，依赖 003 原生快窗与 004 AI 引擎）。
- 交付：
  - 新增 `frontend/design/screens/selection.html`（SEL-1..5：选中与工具条 AI 搜索/翻译/总结/追问/复制、追问卡片、加载/错误/未配置/复制态、面板追问会话、历史边界）；
  - 新增 `content.html`（Markdown 标题/引用/表格/链接/分隔线、消息 hover 动作、用户消息操作、长对话回底）；`input.html`（多行输入、附件上传/完成/失败/删除、发送↔停止、输入框右键菜单、拖拽覆盖层）；`feedback.html`（未配置/离线/限流/密钥失效、AI 测试连接三态、Toast、反馈层级与文案规则）；
  - 新增 `history-more.html`（搜索有/无结果、行菜单、重命名、删除确认）、`settings-more.html`（外观模式/主题切换、热键录制、语言、数据与导出、检查更新、关闭行为确认）；`onboarding.html`（首次启动 3 步、AI 配置引导、权限说明）；`menus.html`（托盘/悬浮球右键菜单、悬浮球五状态）；`quick-window.html`（003 快窗首帧/接续/失败兜底/时序）；`icon-lab.html`（旧→新、9 档、四候选、场景与规则）；
  - `settings.html` 增补设置项并改为可滚动；`native.html` 图标与托盘区同步双气泡；`index.html` 新增“补充设计”节，收录 10 张新板；`tokens.css` 新增划词/工具条与三套主题预览 token，`kit.css` / `board.css` 补充组件与展示板共享类；
  - `scripts/gen_icon.py` 改为双气泡主稿：主气泡平移缩放、右上小气泡、两气泡间加松石色间隙；保留 9 档、16x 超采样、DIB/PNG 结构与留白规则；候选 `stack/spark/ring` 与旧稿分别存入 `preview/app-icon-candidates/`、`preview/app-icon-v1/`；
  - `SLICES.md` 新增 006 全系统划词（含视觉边界、依赖与隐私约束）；`docs/decision-log.md` 新增 D014（双气泡图标）与 D015（002 补充范围 + 006 排期）；`README.md` / `AGENTS.md` / `frontend/design/README.md` 同步。
- 实测证据：
  - Edge headless CDP（file://，420×600 主稿 DPR2、展示板 1380、图集 1440）：10 张新板尺寸为 selection 1380×1282、content 1380×966、input 1380×1298、feedback 1380×1070、history-more 1380×1600、settings-more 1380×1620、onboarding 1380×1130、menus 1380×965、quick-window 1380×1216、icon-lab 1380×1166，全部 0 控制台错误、0 坏图；
  - 主稿/状态/原生层：5 张主稿 420×600（settings 重渲染 840×1200 DPR2），`states.html` 1380×1719，`native.html` 1380×1501，`sheet-02.html` 1380×1108；
  - `index.html` 1440×5454，21 张图片全部加载（`naturalWidth > 0`），27 个链接，0 控制台错误、0 失败请求；
  - `gen_icon.py` 重跑输出 `assets/icon.ico` 119335 bytes / 9 entries / variant=double-bubble，SHA-256 `B49E7A1192A272DF673D8106CE0281AECD57E8FB00D044A9E120AEEF60047090`；`preview/app-icon/*.png` 9 档更新；
  - 完整 `scripts/check.ps1` → 退出码 0、`CHECK OK`（前端 dist/index.html 68.65 kB / gzip 27.53 kB，18 tests passed，release 构建 9.92 s）；未改 `src/`、`frontend/src/`、`Cargo.toml`。
- 教训 / 新坑（已写 TROUBLESHOOTING）：
  1. 新板骨架屏引用了未定义的 `var(--skeleton)`，背景变透明；改用已有 `--surface-3`；
  2. QW-3 alert 的图标 SVG 直接做 flex 子项会被拉成巨大图标，需包一层 `<span class="alert-icon">`；
  3. 固定 600 高的 `.frame` 里 `.view` 不伸展会让内容悬空，需 `.frame .view { flex:1; min-height:0 }`；
  4. `.orb svg` 的固定 58px 会撑破 `--orb-size: 44px` 的小球，统一到 64px 或让 SVG 跟随容器；
  5. 图标实验室里 128/256 原尺寸卡片溢出被裁，改为首行 16–64、单独一行展示 128 与 256 按比例预览；
  6. 静态展示板的 `.messages` 底部留白不足会裁掉向上展开的更多菜单（CNT-2），需加内边距；生成后逐板目测与脚本检查缺一不可。
- 遗留：
  - 006 全系统划词仍未实现，视觉边界见 `selection.html`；
  - 主题切换、热键录制、语言、数据导出、首次引导、托盘/悬浮球菜单、003 快窗均为静态规范；
  - exe 的 RT_ICON 嵌入与 001 蓝色悬浮球仍未改；`--panel` 子进程与快窗落地属于 003。

## 2026-12-17 · 003 · 面板架构重构与启动/内存优化

- 用时：约 4 小时（实现、门禁、延迟/内存/单实例/失败兜底/空闲超时实测与截图收尾）
- 结果：完成，tag `slice-003`；该 tag 原先指向早期 orphan 提交 1922c32，本次移动到 003 完成提交（未推送远端）。
- 交付：
  - 同 exe `--panel` 子进程：`src/panel_host.rs`（拉取、stdin/stdout 线程、退出宽限 2 s）、`src/panel_child.rs`（独立窗口 + wry WebView2、`TrySuspend` + `EmptyWorkingSet`、自定义协议 `floatlite://localhost/index.html`、裁剪浏览器参数）；壳不再承载 WebView2，启动时 `ImmDisableIME`；
  - 行 JSON 协议 `src/core/protocol.rs`：壳→子 `prepare{rect,dpi}` / `show` / `hide` / `quit`，子→壳 `ready` / `shown` / `close_requested` / `failed{message}`；严格字段校验、消息截断、单元测试；
  - 原生 GDI 快窗 `src/ui/quick.rs`（`FloatLiteQuick`）：QW-1 加载态/QW-3 失败兜底、20px 圆角、按 DPI 缩放、spinner 定时器、重试/查看日志/退出按钮、`SetWindowRgn`；
  - `src/app.rs`：快窗与子进程调度、失败兜底（`child failed` / `spawn failed` / 启动超时 10 s）、重试、打开日志、无残留清理；单实例互斥体 `Local\FloatLite.Shell` + `WM_APP_OPEN` 唤醒；
  - `src/cli.rs`：`--panel`、`--panel-idle-seconds`（0..=3600，默认 180）；`latency.ps1` 默认窗口类改为 `FloatLiteQuick`；
  - 前端：`App.vue` 重写为骨架屏→就绪空态（引入 `design/kit.css`），移除 Draft/__floatliteDraft；`__floatliteShown` 后保留 180 ms 骨架屏；保留拖动/关闭/Esc/输入聚焦；
  - 单元测试 18 → 27；证据截图 `docs/shots/003-{quick,panel,panel-hot,error}.png`。
- 实测证据（2026-12-17，2560×1600@144DPI，release）：
  - 门禁：完整 `scripts/check.ps1` → 退出码 0、`CHECK OK`（27 tests passed、fmt/clippy 通过、前端 dist 110.59 kB / gzip 36.07 kB、release 构建 8.14 s）。
  - 快窗延迟：`latency.ps1 -Direct -Iterations 9 -Json`：iterations_ms [30.1, 3.1, 2.8, 2.5, 2.1, 2.5, 2.3, 2.3, 1.8]，first 30.1、median 2.5、p90 30.1、pass=true；热键模式 5 次：[23.1, 8.2, 20.3, 12.6, 6.3]，first 23.1、median 12.6、p90 23.1、pass=true。
  - 冷打开：child spawned → child initialized 372 ms → page load → webview ready 426 ms → child ready → shown 16 ms，全程约 0.45 s；热重开 shown 21 ms。
  - 内存（`mem.ps1`）：空闲壳 1 进程 WS 10.89 MB / Private 1.64 MB / webview2=0；打开 7 进程 WS 399.96 MB / Private 192.82 MB（子进程 WS 20.99 MB / Private 3.2 MB）；关闭挂起后 WS 334.77 MB / Private 190.67 MB（壳 WS 1.04 MB，只修剪工作集）；热重开 WS 376.3 MB / Private 202.82 MB；`--panel-idle-seconds 2`：隐藏 3.5 s 后仅剩壳 WS 12.46 MB / Private 2.04 MB、webview2=0，壳存活。
  - 单实例：第二实例 `shell: existing instance detected, wake_sent=true` 后 exit 0；原壳收 `shell: wake requested by another instance` 后打开面板。
  - 失败兜底：`WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` 指向不存在目录 → 子进程 `ERROR panel: fatal: 创建 WebView2 失败：… HRESULT(0x80070002)`；壳 `ERROR panel: child failed` + `WARN panel: aborting child pid=… (child failed)`；快窗切 QW-3（`003-error.png`）；真实鼠标点“重试”→ `panel: retry requested` → 再 spawn → 再次失败；点“退出 FloatLite”→ 退出码 0、`shell: shutdown complete`；无残留子进程。
  - 截图：`003-quick.png`（QW-1 原生快窗）、`003-panel.png`（空态）、`003-panel-hot.png`（热重开）、`003-error.png`（QW-3 失败兜底）。
- 教训 / 新坑（已写 TROUBLESHOOTING）：
  1. PowerShell `PostMessageW(hwnd, WM_LBUTTONDOWN, 1, MAKELPARAM(x,y))` 模拟点击快窗无任何动作；改用真实鼠标 `SetProcessDPIAware` + `SetCursorPos` + `mouse_event(2/4)` 才触发重试/退出；点击测试用真实输入；
  2. `ProcessStartInfo UseShellExecute=false` 启动的 GUI 子进程继承 stdout 管道句柄，外部 `powershell -File script.ps1 | Out-String` 会一直等 EOF 挂起；脚本先结束 app 或输出到文件；
  3. `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` 指向不存在目录可稳定模拟 WebView2 初始化失败（0x80070002）；
  4. 快窗失败态也必须在原生 GDI 中完成文案与按钮，不能依赖 WebView；
  5. `__floatliteShown` 到达时页面早已加载完，骨架屏会 0 ms 闪切；`App.vue` 延迟 180 ms 再切就绪。
- 遗留：
  - 打开面板内存仍以 WebView2 为主（私有 ~192.8 MB、WS ~400 MB），未达到 ≤80 MB 初始预算；003 保留 WebView2 面板子进程方案（空闲超时彻底销毁），若 004 体验无法接受再评估纯 Rust 原生 UI（D016 复评触发）；
  - 挂起只修剪工作集，Private 不回落；
  - exe RT_ICON、桌面/开始菜单快捷方式未做；悬浮球仍为 001 蓝色三点；
  - 面板正文仅空态与输入框占位，无 AI 对话/历史/设置（004）。

## 2026-12-18 · 004 前置 · 面板就绪握手、位置记忆与可缩放（ISSUE-0005/0006/0007）

- 用时：约 40 分钟（复现、实现、debug/release 验证与文档收尾）
- 结果：完成；不新增 tag，作为 `slice-004` 分支上的 004 前置提交；三个 issue 状态 `fixed`（待用户验收）。
- 背景：用户 Q8 反馈面板停在加载骨架、移动后位置不记忆、希望自由缩放；确认先修 0005，再做 0006/0007；Q3 密钥规则选选项 1（D017）。
- 交付：
  - 就绪握手：`src/core/ipc.rs` 新增 `Command::PageReady`；`src/panel_child.rs` `notify_frontend_shown()` 仅在 visible 时通知，`do_show` 与 `on_page_finished`（visible 时）都补发；`frontend/src/App.vue` 挂载后发 `{cmd:'ready'}`，`__floatliteShown` 可重复调用（保留 180 ms 骨架）。
  - 可缩放：`src/core/ipc.rs` 新增 `Command::Resize(ResizeEdge)`（n/s/e/w/ne/nw/se/sw）；`frontend/src/App.vue` 增加 8 个把手；`src/panel_child.rs` 加 `WS_THICKFRAME`、`WM_NCCALCSIZE` 0、`WM_GETMINMAXINFO`（最小 360×480 逻辑、最大工作区）、`WM_SIZE` 重算圆角、`WM_EXITSIZEMOVE` live clamp + 上报 Geometry。
  - 几何持久化：新增 `src/panel_state.rs`（`%LOCALAPPDATA%\FloatLite\panel.json`，版本 / 逻辑宽高 / 物理 left/top，原子写，失败回退 `%TEMP%`）；`src/core/protocol.rs` 新增 `ChildToShell::Geometry`；`src/core/layout.rs` 新增 `unscale` / `min_panel_size` / `clamp_panel_rect`；`src/app.rs` 启动加载、打开时恢复并按当前工作区夹紧；`src/lib.rs` 注册模块。无密钥 / 敏感数据。
  - 测试：新增 11 个单测（ipc 白名单、layout 最小尺寸 / 逻辑换算 / 夹紧、protocol 几何往返、panel_state 存取），总数 27 → 38；证据截图 `docs/shots/004-pre-*.png`（5 张）。
- 实测证据：
  - 门禁：`cargo fmt`；`cargo test` 38 passed / 0 failed；`cargo clippy --all-targets -- -D warnings` 通过；完整 `scripts/check.ps1` → 退出码 0、`CHECK OK`（release 构建成功）。
  - 0005：debug + `--dev-url` 复现（第二次打开 `page load started` 晚于 `shown`，修复后 `PageReady` + `page ready while visible` + `page finished while visible` 进入空态）；release `--panel-idle-seconds 2` 连续 10 次冷打开（每次 child spawn → PageReady → shown → closed → idle destroy），10/10 标题栏「就绪」；日志计数 `open begin=10`、`child spawned=10`、`shown in=10`、`ipc: PageReady=10`、`page load finished=10`、`closed=10`、`destroy=10`。
  - 0006/0007：debug 与 release + 144 DPI 实测 8 个把手（E/W/N/S/NE/NW/SE/SW）均触发 `ipc: Resize(...)` 并上报 `geometry`；最小 360×600 / 360×480 生效，最大夹到工作区 2560×1528；移动后 `panel.json` 更新，关闭重开 `open begin rect=(1380,592 540x900)`，杀进程重启后仍恢复相同 rect；越界保存几何被 `saved geometry clamped to work area` 平移回工作区；SW 溢出拖动 `geometry clamped live to (982,472 1255x1056)`。
  - 快窗跟随：保存几何 360×480 时，WebView2 失败态（`WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` 指向不存在目录）快窗 rect = (1380,592 540×720)，截图 `004-pre-0007-quick-error-360x480.png`。
  - 100% DPI 实机缩放未测；96 DPI 数学（`unscale` / `min_panel_size` / `clamp_panel_rect`）由单测覆盖，144 DPI 8 个把手已实测。
- 教训 / 新坑（已写 TROUBLESHOOTING）：
  1. show 时一次性 `evaluate_script` 不可靠：`PageLoadEvent::Finished` 来自 `NavigationCompleted`，页面可能在 show 后加载 / 重载；前端主动 `ready` + 可见时补发才稳。
  2. `WS_THICKFRAME` 需配 `WM_NCCALCSIZE` 返回 0 去非客户区；wry 已处理 `WM_SIZE` 更新 WebView2 bounds，本进程只重算圆角区域 / 夹紧 / 上报。
  3. 圆角窗口角部外接正方形角落被 `SetWindowRgn` 裁掉，拖角必须按在圆角内侧可见弧区；自动化测试点要避开被裁区域。
  4. live clamp 是平移整个窗口而非压缩尺寸；验收应按“窗口在工作区内、尺寸在范围内”判断。
- 遗留 / 待办：
  - ISSUE-0005/0006/0007 状态 fixed，待用户验收后关闭；100% DPI 实机缩放待验。
  - 004 实现待 Q3 第 3 问（配置屏字段：是否官网链接 / 保留模型）；Rust 侧配置 / 凭据 / 请求可按 SPEC 准备。
  - 003 遗留 0001–0004 未变；D016 打开内存复评留待 004 后。

## 2026-12-18 · 004 · AI 对话（Rust 原生引擎 + 轻量展示）

- 用时：约一天（跨 2026-12-17/18 多轮：设计确认、实现、release + mock 验收、文档收尾）
- 结果：完成；分支 `slice-004`，tag `slice-004`；实现、单测与验收证据均已提交。
- 背景：按已确认的 Q1（只做 OpenAI 兼容）、Q2（测试连接 `/models` + 404/405 回退）、Q3 选项 1（密钥规则边界，D017）、Q4（B1 每会话 JSON）、Q5（关闭面板继续生成）、Q6（核心闭环，重命名 / 高亮 / 编辑等留 004b）、Q7（发送全部历史）、Q8（004 前置 0005/0006/0007 先做）与 A1 WinHTTP / B1 / C1 markdown-it 方案实现。**Q3 第 3 问（配置屏字段：官网链接 / 模型）未获用户答复**，按推荐默认实现（保留模型、无官网链接），记录 ISSUE-0008（deferred）。
- 交付：
  - Rust AI 引擎 `src/ai/`：`config.rs`（配置校验、URL、测试连接）、`credentials.rs`（Windows 凭据 `FloatLite/AI-API-Key`）、`http.rs`（WinHTTP + 取消）、`sse.rs`（流式解析）、`history.rs`（每会话 JSON、原子写、本地搜索）、`engine.rs`（请求线程、状态机、流式落库、停止 / 重新生成 / 删除 / 清空）、`protocol.rs`（AI 命令 / 事件 + 手写 Debug 脱敏）；`src/panel_child.rs` / `panel_host.rs` / `app.rs` / `events.rs` / `core/{protocol,ipc}.rs` 接协议与调度；`Cargo.toml` 加 WinHTTP / Credentials features。
  - 前端：`frontend/src/components/{ChatView,ConfigView,HistoryView,MarkdownBody,ChatErrorAlert,Icon}.vue`、`frontend/src/lib/{ai,markdown,format,clipboard}.ts`、`frontend/src/store/ai.ts`、`App.vue`；`markdown-it` 依赖；对话 / 历史 / AI 配置三屏、错误条、停止 / 重试 / 重新生成 / 代码复制、密钥掩码 / 显隐 / 复制 / 清除二次确认、测试连接三态。配置与历史在 `%LOCALAPPDATA%\FloatLite\`（`config.json` 无密钥，`history\<id>.json`）；密钥只存 Windows 凭据管理器。
  - 修正：`AiRequest` 不再 derive Debug，`src/ai/protocol.rs` 手写 Debug（ConfigSave / ConfigTest key 显示 `[redacted]`，Send 只显示 `text_chars`，HistoryList 只显示 `has_query`），新增单测 `request_debug_redacts_secrets_and_prompt`，修复旧版 `panel_child.rs:516` 日志泄露密钥 / prompt（旧日志已删除）；`scripts/mem.ps1` 改为汇总所有 `floatlite` 根进程及其后代，避免漏算壳。
  - 测试：单测 38 → 71（SSE、配置、历史、错误映射、凭据校验、协议、Debug 脱敏等）；证据截图约 20 张（`docs/shots/004-*.png`）。
- 实测证据（2026-12-18，release，2560×1600@144DPI，面板约 630×900，本地 mock SSE + 8 s 慢 mock）：
  - 门禁：完整 `scripts/check.ps1` → 71 passed / 0 failed，fmt / clippy 通过，前端 typecheck + build（`dist/index.html` 260.66 kB / gzip 92.52 kB），release 构建 19.40 s，`CHECK OK`。
  - 配置 / 密钥：保存后 `config.json` 只有 base_url / model / version，无密钥；`cmdkey /list` 显示 `FloatLite/AI-API-Key`；配置页眼睛显隐、复制、清除二次确认均实测；重建后的日志仅 `Ai(ConfigSave ... key: Some("[redacted]"))` / `Ai(Send { ... text_chars: 12 })`；`%LOCALAPPDATA%\FloatLite` 与仓库文件（含 PNG 二进制）扫描测试密钥无命中。
  - 测试连接：开始（8 s 慢 mock）→「测试中…」；成功（193 ms / 2558 ms，显示模型、耗时、未使用 HTTPS）；失败（无监听端口，一句原因 + 重试，无密钥）；测试期间磁盘 `config.json` 保持原地址，不保存表单。
  - 流式与错误：真实流式增量、停止（interrupted，保留 1496 chars）、隐藏继续生成 60 段、HTTP 500 错误条 + 重试（日志 `Ai(Regenerate ...)`，mock 二次 POST）；`004-stop-*.png`、`004-hidden-during-stream.png`、`004-chat-error-retry*.png`。
  - 历史：跨重启恢复 6 条消息（Markdown / 错误 / 停止状态）；本地搜索不联网（mock 日志行数不变）；单条删除与清空均二次确认，删除后仅余另一 JSON、config / 凭据不变；`004-history-*.png`。
  - 面板重建：生成中隐藏 → 空闲销毁 panel（`destroying child pid=2744 (idle timeout)`）→ 壳内继续生成并落库（mock 随后 `LONG STREAM DONE`，history streaming → done 2040 chars）→ 生成中重开恢复流式（pid=21580 轮，`004-idle-reopen-while-streaming.png` / `...-done.png`）。生成完成且空闲销毁后重开显示「新会话」空态（结果在历史），记录 ISSUE-0009。销毁后仅剩壳，`webview2=0`。
  - 内存 / D019 复评：启动空闲壳 WS 11.05 / Private 1.67 MB（003 为 10.89 / 1.64）；使用过面板后壳约 17.09 / 3.44 MB（观察项）；打开面板全量 8 进程 WS 391.99–402.83 / Private 152.69–173.69 MB（003 记录 399.96 / 192.82）；D016 复评保留 WebView2 `--panel` 子进程，仍高于 ≤80 MB 预算（ISSUE-0001 open）。
  - 视觉：按 002 瓷白松石、20px 圆角、teal 主色目视核对对话 / 历史 / AI 配置三屏与消息操作。真实第三方 OpenAI 兼容服务由用户 2026-12-18 手测正常（自动化端到端使用本地 mock）。
- 教训 / 新坑（已写 TROUBLESHOOTING）：
  1. 含密钥或用户内容的协议类型不要 derive Debug；`ipc: {command:?}` 一旦打印就会把密钥 / prompt 写入日志，必须手写脱敏 Debug 并有单测；修复后必须重建并重启 release，清理旧日志。
  2. 本地 mock SSE 的 chunked 响应在 `[DONE]` 后必须有终止块 `0\r\n\r\n` 并关闭连接，否则 WinHTTP 等到 60 s receive timeout；旧 mock 过度转义反引号也会让 Markdown 显示异常。
  3. markdown-it 必须 `html:false` 并用自定义 `link_open` / `image` / `fence` 渲染器落实「仅 https? 链接、无远程图片、代码转义 + 复制」；前端当前无单测脚本。
  4. WebView2 真机自动化：`Snapshot(use_dom)` 对 wry 不可用；密码框用 Click + Clipboard + Ctrl+V；截图 `save_path` 先删旧文件；`run_code` 内不要用 `mcp__windows__Wait`；全屏坐标先裁剪并按 origin / 1.333 换算。
  5. `mem.ps1` 取第一个 `floatlite` 会漏壳，已改为所有根进程；统计打开面板内存时先确认 8 进程口径。
  6. 空闲销毁只销毁面板子进程，生成在壳内继续；完成后 active 被清空导致重开为新会话空态（ISSUE-0009），生成中重开可恢复。
- 遗留：
  - ISSUE-0001（WebView2 内存，open，D019 保留方案）、0002（挂起 Private 不回收）、0003（exe RT_ICON）、0004（悬浮球旧视觉）未变；ISSUE-0005/0006/0007 已 fixed（待用户验收，100% DPI 实机缩放未测）。
  - ISSUE-0008（Q3 第 3 问配置屏字段，deferred，按默认实现）；ISSUE-0009（生成完成且空闲销毁后重开新会话空态，open）；ISSUE-0010（AI 配置页按接口地址自动获取模型列表按钮，open，未决策）。
  - 真实第三方 OpenAI 兼容服务用户已于 2026-12-18 手测正常；壳使用后内存（约 17 / 3.4 MB）待观察。
  - 收尾清理：测试用 config / history / logs、临时 mock 脚本与含明文密钥的临时截图、测试凭据与剪贴板均已清除；`%LOCALAPPDATA%\FloatLite` 仅留 003 前的旧 `history.json` / `settings.json`（非本片产物，未删）。

## 2026-12-18 · 问题台账清理 + ISSUE-0003/0004（exe 图标与悬浮球 002 视觉）

- 用时：约 30 分钟（实现核对、真机交互验证与文档收尾）
- 结果：完成；删除已解决的 ISSUE-0005/0006/0007 台账文件；修复并验证 ISSUE-0003（exe RT_ICON 嵌入）与 ISSUE-0004（悬浮球按 002 稿落地），删除这两个问题文件；未改 0001/0002/0008/0009/0010/0011。无新 tag/commit。
- 决策：D021（exe 图标由 `build.rs` 调 Windows SDK `rc.exe` 编译 `.res` 并链接；悬浮球按 002 稿原生自绘，不引运行时依赖）。
- 交付：
  - `build.rs`：`embed_icon()` 写 `1 ICON "<assets/icon.ico>"` 资源脚本，`rc.exe /nologo /fo ...` 编译并交链接器（`cargo:rustc-link-arg-bins`）；`find_rc()` 依次查 `RC` 环境变量、PATH、`WindowsSdkDir\bin` 与 `Program Files (x86)\Windows Kits\10\bin\<最新版本>\<arch>`；`rerun-if-changed=assets/icon.ico`。
  - `src/core/geometry.rs`：`OrbState` 五态（Idle/Hover/Pressed/Dragging/Open）、64 逻辑 px 视觉圆、48 逻辑 px 透明阴影边距、渐变/气泡/阴影/光圈绘制与 `inside_orb` 命中测试；新增 3 个单测（共 11 个）。
  - `src/ui/orb.rs`：分层窗口按带边距尺寸创建与 ULW 绘制；悬停/按下/拖动/打开状态切换、3 px 拖动阈值、`TrackMouseEvent` 离开处理、`visual_rect()` 供面板定位；`src/app.rs` 面板定位改用可见圆矩形。
  - 单测 71 → 74。
- 实测证据（2026-12-18，release，2560×1600@150%）：
  - 完整门禁 `scripts/check.ps1`：74 passed / 0 failed，fmt / clippy / 前端 build / release build 通过，退出码 0，`CHECK OK`。
  - ISSUE-0003：`target\release\floatlite.exe` 含 RT_GROUP_ICON ×9、RT_ICON ×9，各档 SHA 与 `assets/icon.ico` 对应图标一致；提取的 32×32 图标为松石圆角双气泡，截图 `docs/shots/issue-0003-exe-icon.png`。
  - ISSUE-0004：真机截图 `docs/shots/issue-0004-orb-{idle,hover,pressed,dragging,open}.png`；悬停上浮、按下缩小变暗、拖动跟手放大、面板打开显示松石光圈；真实点击开关面板，面板定位在球左上方不重叠；拖动 3 px 阈值生效（拖动后抬起不误开面板）；关闭面板后无残留子进程（按设计子进程隐藏待 180 s 空闲销毁）。
  - 测试实例已停止，未留运行进程。
- 教训 / 新坑（已写 TROUBLESHOOTING）：
  1. rc.exe 不一定在 PATH 中，需从 Windows SDK 安装目录查找并按数字版本取最新；
  2. 分层球窗口必须包含透明阴影边距，命中测试只认可见圆，面板定位用 `visual_rect` 而非窗口矩形；
  3. PowerShell 默认 DPI-unaware，自动化鼠标用真实输入或先设 DPI 感知；
  4. 几何单测取色点要避开中心白色气泡。
- 遗留 / 待用户决策：
  - ISSUE-0002（挂起只修剪工作集、Private 待空闲销毁回收）：接受现状并记决策，还是提前回收 Private？
  - ISSUE-0008（配置屏字段：是否加官网链接、是否保留模型）：接受默认（无官网链接、保留模型）还是调整？
  - ISSUE-0009（生成完成且面板空闲销毁后重开为空会话）：保持，还是恢复最近完成会话（同时定义「新会话」）？
  - ISSUE-0010（按接口地址自动获取模型列表）：未决策小功能，需按钮位置、请求时机/参数、列表 UI、失败兜底及与测试连接的关系。
  - ISSUE-0001（打开面板内存仍以 WebView2 为主）、ISSUE-0011（通用符号计算按需 worker）按之前结论暂后置；D020 已记录。
- 备注：`SPEC.md` 仍为已完成的 004 切片记录，本次为问题台账清理与缺陷修复，未重写 SPEC。

## 2026-12-18 · 004 收尾（ISSUE-0002/0008 决策，ISSUE-0009/0010 实现并验证）

- 用时：约 40 分钟（决策对接、Rust/前端改动、release + 本地 mock 真机验收、文档收尾）
- 结果：完成。ISSUE-0002 选 A（接受挂起只修剪工作集、Private 待空闲销毁回收），ISSUE-0008 接受默认配置屏字段；ISSUE-0009 实现重开恢复最近完成会话、「新建」后保持空态；ISSUE-0010 实现配置页模型列表手动获取、单选搜索与回填。四项均删除台账，无新 tag/commit。
- 决策：D022（0002 + 0008）、D023（0009 + 0010）。
- 交付：
  - Rust：`src/ai/engine.rs` 记录最近会话并在同步快照返回，活动会话状态优先；新增 `ModelList` 请求，复用配置 `/models` URL 推导与已存凭据，删除失败/空列表/不支持时给出可读原因，返回去重后的模型 id 列表（上限 2000）。
  - 前端：`frontend/src/components/ConfigView.vue` 模型输入框右侧加「获取模型列表」按钮（模型输入仍整行宽），弹层单选 + 搜索 + 应用；`frontend/src/store/ai.ts` 区分活动流式会话与恢复的已完成会话；「新建」清空并阻止旧完成会话回弹；协议与白名单同步扩展。
  - 测试：单测 74 项，`cargo test`、clippy、typecheck、前端 build、release 构建均通过。
- 实测证据（2026-12-18，release，2560×1600@150%，隔离测试目录 + 本地 mock 127.0.0.1:8765，`--panel-idle-seconds 2`，真实配置未动）：
  - 模型列表：`GET /v1/models` 返回 12 个模型；弹层单选 + 搜索 `mock` 过滤到 mock-alpha/beta/gamma；选 `mock-beta` 应用后输入框回填，保存后 `config.json` 为 `{"base_url":"http://127.0.0.1:8765/v1","model":"mock-beta","version":1}`；`/nomodels/v1` 返回 HTTP 404 时表单内提示「接口不支持模型列表（HTTP 404）」，手工输入保留。
  - 会话恢复：30 段长流生成中隐藏并空闲销毁（日志 `panel: destroying child pid=12752 (idle timeout)`）→ 完成后重开恢复「长流测试一」全部 30 段；点「新建」为空态，隐藏销毁重开仍为空；另一轮生成中隐藏销毁后重开显示「生成中」并继续至完成；历史屏列出两会话并可打开旧会话。
  - 截图（`docs/shots/`）：`0010-model-modal.png`、`0010-model-search.png`、`0010-model-selected.png`、`0010-model-error.png`、`0010-model-button.png`、`0009-reopen-done.png`、`0009-newchat-reopen.png`、`0009-reopen-streaming.png`、`0009-streaming-done.png`、`0009-history-list.png`。
  - 门禁：完整 `scripts/check.ps1` → 74 tests passed / `CHECK OK`（fmt / clippy / 前端 typecheck + build / release 构建）。
- 教训 / 新坑：
  1. 恢复已完成会话时前端不能沿用「有 active_session 就是生成中」的判断，否则会禁用发送 / 删除 / 清空；必须按消息/会话状态区分。
  2. 新建会话意图需在壳侧持久为「无最近会话」或前端显式清空，避免空闲销毁重开后旧完成会话回弹。
  3. 模型列表按钮复用 `/models` 解析与 URL 推导，但状态独立于「测试连接」；失败提示走表单内联而不是弹窗。
  4. 截图裁剪要用工具保存后的实际像素尺寸（1728×1080 预览）而非物理屏幕坐标，否则得到黑图。
- 遗留：
  - 台账仅剩 ISSUE-0001（打开面板内存仍以 WebView2 为主，open，D019 保留方案）与 ISSUE-0011（通用符号计算按需 worker，deferred）；0002 已接受现状，0008 字段确认，0003–0007 已解决。
  - 未做 100% DPI 实机缩放验证（0007 遗留）。下一片仍为 005（截图 / OCR / 本地 ASR 与 LLM worker）。

## 2026-12-18 · 005 图片附件与截图提问

- 用时：未精确计时（2026-12-18 当日：重定需求与回退旧 005、实现、release 真机验收、收尾；本地 mock 测试配置备份时间 16:27）。
- 结果：完成，tag `slice-005`。旧版 005（全局截图热键 / 原生截图动作条 / OCR / 一次性翻译 / 本地 ASR 与 LLM worker）整体回退；按用户重定的豆包式流程完成图片附件与截图提问，并修复收尾中发现的「历史图片缺失静默降级纯文本」。真机验收 10 项全部通过，门禁 81 tests passed / `CHECK OK`。
- 决策：D024（005 范围重定、悬浮球双气泡、上传 / 保存对话框在 `--panel` 子进程、GDI 抓屏、缺图明确报错、OCR/ASR 转 issue）。
- 交付：
  - Rust：新增 `src/imaging.rs`（png/jpg/webp/bmp 解码、统一 PNG、缩略图、16 MB / 16000 px 校验、data URL）、`src/capture.rs`（虚拟屏幕并集 GDI BitBlt + CF_DIB）、`src/ui/region.rs`（选区分层窗：8 把手 / 拖动 / 新建选区 / 尺寸标签 / 工具条 / Enter / Esc）；`src/ai/engine.rs` 内存待发图片、`build_chat_body` 注入 image_url 且缺图报错、send 绑定图片并落盘；`src/ai/history.rs` 消息 image 元数据、图片路径、删除 / 清空清图；`src/ai/protocol.rs`、`src/core/{ipc,protocol}.rs` 附件 / notice / 上传 / 共享 / 保存命令与严格校验；`src/app.rs` 隐藏恢复与截图调度；`src/panel_child.rs` 原生上传 / 保存对话框；`src/core/geometry.rs` 悬浮球双气泡；依赖 `base64`、`image`（png/jpeg/webp/bmp）与 Win32 对话框 / 数据交换 features。
  - 前端：`ChatView.vue` 输入框「+」三项菜单、待发缩略图 +「解释图片 →」+ 移除、用户消息图片 +「保存图片」；`store/ai.ts` 待发附件 / 发送绑定 / 默认「解释图片」/ notice；`App.vue` 事件接入；`lib/ai.ts` 类型与协议。
  - 图标：悬浮球改为松石圆 + 白色双气泡（主气泡 + 右上小气泡，与应用图标同构；64 逻辑 px / 五态不变）；界面 `.mark` 仍单气泡；收尾时发现并修正「历史图片缺失静默降级纯文本」的问题。
  - 文档：`SPEC.md` 验收记录与偏差、`SLICES.md`、`README.md`、`AGENTS.md`、`frontend/design/README.md`、`docs/decision-log.md` D024、`TROUBLESHOOTING.md` 005 实测坑、`docs/issues/0012-ocr-screenshot-actions.md` / `0013-local-asr-llm-worker.md` 与索引；新增 release 证据 `docs/shots/005-*.png`（20 张）。
- 实测证据（2026-12-18，release，2560×1600@150%，本地 mock 127.0.0.1:8765 + 备份后替换测试 config；收尾已按字节恢复真实 config、停止 mock 与 release 进程）：
  - 「+」三项菜单、外部点击 / Esc 关闭；上传 200×142 JPEG → 缩略图 +「解释图片 →」→ 发送，mock 请求含 image_url，历史 `msg-4.png` 与 image 元数据存在；共享屏幕抓 2560×1600 直接成待发；区域截图 279×198 / 222×223、8 把手 / 整体拖动 / 新选区 / 尺寸标签；复制写 CF_DIB 且不附加（PIL 读回 1536×960），Esc 取消；确认后恢复面板并保留输入草稿与待发缩略图（`005-draft-kept.png`）。
  - 发送后 mock 返回「模拟回复：已收到图片。」；追问第二条请求仍带同一 image_url（len 12242）且不重复上传；保存图片对话框默认 `floatlite.png`，写出文件 SHA-256 `16BDC28FD5CF41B1CEDDAA6CB6AD6C3D2E1F7368C966DE65E10D9E94634EB01F` 与 `history\images\<session>\msg-0.png` 一致；重开会话显示图片（`005-history.png`）；删除会话 / 清空历史后对应 JSON 与 `history\images\<session>\` 均不存在（文件核对）；整体重启后历史列表与旧会话可读；悬浮球重启截图 `005-restart-orb.png` 为双气泡。
  - 内存（`scripts/mem.ps1`）：空闲壳 1 进程 WS 11.53 / Private 1.71 MB；面板打开 8 进程 WS 483.89 / Private 238.42 MB；共享屏幕截图后 WS 422.92 / Private 251.74 MB；关闭面板挂起 3 s 后 WS 408.25 / Private 250.25 MB。
  - 门禁：完整 `scripts/check.ps1 -SkipInstall` → 前端 typecheck + 单文件构建（dist/index.html 274.50 kB / gzip 95.53 kB）、cargo fmt、clippy、81 tests passed、release 构建通过，输出 `CHECK OK`（exit 0）。
- 教训 / 新坑：
  1. 自动化坐标：Windows-MCP 截图是 1728×1080 预览，需 ×1.481481 转物理；WebView2 面板用 UIA Snapshot（`use_ui_tree:true`）直接拿按钮物理坐标更稳；选区覆盖窗不一定拿到键盘焦点，Enter 可能发给别的窗口，点「确认」并看 `capture: confirmed` 日志。
  2. PowerShell 5.1 `Set-Content -Encoding UTF8` 写配置会带 BOM，配置被当成无配置；用 `[IO.File]::WriteAllText` + 无 BOM UTF8，并且测试前备份真实配置、收尾按字节恢复。
  3. 文件对话框放在 `--panel` 子进程（owner 与面板同进程），上传经 base64 行 JSON 传壳、壳解码校验；保存由子进程读 HistoryStore 后写出；不要把对话框和磁盘读写散回壳侧。
  4. 历史消息带 image 但原图缺失时必须报错，不能静默降级纯文本；`build_chat_body` 返回 Result 并保留单测断言。
  5. GDI BitBlt 仅解决本片最小需求；HDR / 受保护内容 / 多显示器不同缩放未验证，后续视需要换 WGC（记 ISSUE / SPEC 偏差）。
- 遗留：
  - 台账：ISSUE-0001（打开面板内存仍以 WebView2 为主，open）；ISSUE-0011（SymPy 类按需 worker）、0012（OCR / 一次性翻译 / 截图动作条）、0013（本地 ASR / LLM worker）均 deferred；旧 0003–0010 已解决。旧 005 的 OCR / ASR 等不在本片。
  - 未做：非法 / 超大上传 UI 实拍（仅单测）；重新生成带图单独真机回归（与追问共用 build_chat_body）；多显示器不同缩放 / HDR / 受保护窗口；桌面快捷方式（本机无，用户「桌面图标」按悬浮球解释）；100% DPI 实机缩放仍待验。下一片候选为 006（全系统划词）。
  - 工作区保留用户侧 `.gitattributes` 未提交改动，未纳入本片提交。

## 2026-12-18 · 测试方式改为真实配置 + 隔离数据目录（D025）

- 用时：约 10 分钟。
- 结果：新增 `scripts/test-launch.ps1`（复制真实 config.json 到 `%TEMP%\FloatLite-test\FloatLite`，仅对测试进程覆盖 `LOCALAPPDATA` 后启动 release；密钥仍由应用从 Windows 凭据管理器读取）；更新 `DEV.md` §6、`AGENTS.md` 常用命令 / 目录地图 / 当前状态、`docs/decision-log.md` D025。未改产品代码与测试。
- 实测：`-NoLaunch` 成功准备隔离目录并复制真实 config.json（base_url `https://maas.qianwenaiapi.com/compatible-mode/v1`、model `deepseek-v4.1-flash-1214`，无密钥）；隔离目录落盘位置正确；当前有用户 dev 实例运行时，不带 `-NoLaunch` 的启动前检查按预期拒绝并列出 PID。完整启动路径待 dev 实例退出后用 release exe 复验。
- 教训：用户真实配置的凭据条目 `FloatLite/AI-API-Key` 全局唯一，测试 UI 中不要保存新密钥；测试实例与日常实例因单实例互斥不能同时运行。

## 2026-12-18 · 005 收尾（ISSUE-0014 / 0015 / 0016）

- 用时：约 40 分钟（实现、对比实测、release 真机验收与录屏、文档收尾）。
- 结果：完成。截图选区改为初始手动框选（不再自动预选 60%；无选区不能确认 / 复制；拖拽新建时仅画虚线框，松手后才显示把手 / 标签 / 工具条）；选区覆盖窗改离屏双缓冲并整窗一次 BitBlt，消除拖动 / 缩放闪烁；共享屏幕点击→附件事件由基线 651 ms 降至 329–377 ms（约省 42–49%）。完整 `scripts/check.ps1` → 85 tests passed / `CHECK OK`；已删除 0014 / 0015 / 0016 台账。
- 决策：无新增不可逆决策。0016 采用 PNG Fast+Up 编码、抓屏延时 120 ms，并保留 CAPTUREBLT（包含分层窗口；实测去掉仅快约 8–56 ms，不值得失去该能力）。
- 交付：
  - `src/ui/region.rs`：`Drag::New.before` / `RegionState.sel` 改为 `Option<Sel>`；新增 `BackBuffer`（离屏 DIB，Drop 释放）、`HitTarget`、`selection_on_release`、`crop_selection`、`hit_target`；初始 `sel: None` 并画居中提示「按住鼠标拖动框选区域 · Esc 取消」；`paint` 懒建后缓冲，dimmed + 选区原图 + overlay 合成后一次 `BitBlt`；拖拽新建中只画选区框；无选区时确认 / 复制直接返回。新增 4 个单测（无选区点击必新建、工具条 / 把手 / 移动命中、微小拖拽恢复原选区、确认 / 复制需选区）。
  - `src/app.rs`：`State.capture_started: Option<Instant>` 计时；`begin_capture` 起点；日志 `capture: grabbed … in … ms (+…)`、`capture: encoded …`、`capture: restore requested (+…)`、`capture: attachment dispatched (+…)`。`src/panel_child.rs`：附件下发成功后日志 `panel: pending attachment delivered`。
  - `src/capture.rs`：新增 `capture: bitblt {} ms, copy {} ms` 计时日志（保留用于后续排查）；`CAPTURE_DELAY_MS` 160 → 120；保留 `CAPTUREBLT`。
  - `src/imaging.rs`：PNG 改为 `PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Up)`；2560×1600 合成图 release 基准 204.9 ms → 26.2 ms（PNG 3,073,700 B 不变），实拍 2560×1600 抓屏编码 54–56 ms（PNG ~1.12 MB）。
  - 证据：新增 `docs/shots/005-wrap-region-no-selection.png`、`005-wrap-region-drag.png`、`005-wrap-region-drag.gif`（74 帧，1,774,829 B）、`005-wrap-region-recording-mid.png`、`005-wrap-region-recording-end.png`、`005-wrap-share-pending.png`；临时录屏脚本 `%TEMP%\fl-record-region.py`（Pillow ImageGrab + ctypes 鼠标，DPI-aware）不在仓库。
  - 文档：删除 `docs/issues/0014-screenshot-manual-selection.md`、`0015-screenshot-region-flicker.md`、`0016-share-screen-latency.md`，更新台账索引、`SPEC.md` 验收记录、`SLICES.md`、`README.md`、`AGENTS.md`、`TROUBLESHOOTING.md`。
- 实测证据（2026-12-18，release，2560×1600@150%，`scripts/test-launch.ps1 -ExePath .\target\release\floatlite.exe` 隔离启动，真实 config 只读、密钥由凭据管理器读取）：
  - 手动框选：打开「+ → 截图提问」初始全屏暗化 + 居中提示，无选区 / 把手 / 工具条；拖动 (700,400)→(1300,800) 松手后显示 `600 * 400` 标签、8 把手与复制 / 取消 / 确认工具条；点确认后恢复面板并出现裁剪图待发缩略图；再次打开无选区按 Enter 无反应（覆盖层仍在），Esc 取消（日志 `capture: cancelled` / `panel: shown`）。
  - 选区动效：录屏覆盖新建拖动、整体移动 (+100,+100)、右下把手缩放 (+60,+50)；逐帧检查未见闪烁 / 闪白，拖拽中仅虚线框、松手后才显示把手与尺寸标签。
  - 共享屏幕计时：12:32:40.608 点击 → 40.681 面板隐藏 → `bitblt 107 ms, copy 11 ms` → grabbed 120 ms (+258 ms) → encoded 56 ms（png=1,119,179 B）→ restore +318 ms / dispatched +319 ms → panel shown 54 ms → 12:32:40.985 附件送达 = 377 ms。同方案前一次实测 329 ms（bitblt 74 / copy 6 / grabbed 82 / encoded 54 / panel shown 65）；基线（Fast+Adaptive、延时 160 ms）651 ms；去掉 CAPTUREBLT 实验 321 ms。
  - 门禁：完整 `scripts/check.ps1` → 85 tests passed / `CHECK OK`（fmt / clippy / 前端 typecheck + build / release 构建）。
- 教训 / 新坑：
  1. 选区覆盖窗每帧直绘 `StretchDIBits` 易闪，必须离屏双缓冲再一次提交；拖拽新建过程中不要画把手 / 标签，松手后再画，避免抖动与视觉噪声。
  2. 自动化测试 exe 最终名必须是 `floatlite.exe` 并放独立目录，否则单实例守卫与 `Get-Process -Name floatlite` 检查会漏；清理用 `Get-CimInstance Win32_Process` 匹配 `floatlite*`。
  3. 工具 Wait 的 `duration` 必须为整数秒；MCP Move 用 `from_loc + loc + drag` 完成拖拽；截图 `save_path` 保存的是预览尺寸，物理坐标需按比例换算。
  4. 静态截图不能证明「不闪」，用 Pillow ImageGrab + ctypes 鼠标模拟录制 GIF 作动效证据。
  5. `test-launch.ps1` 与隔离数据目录可安全做真机验收但不改真实配置；测试实例不要保存新密钥。
- 遗留：
  - 台账现存：0001（open）、0011 / 0012 / 0013 / 0017（deferred）；0014 / 0015 / 0016 已解决删除。
  - 多显示器不同缩放 / HDR / 受保护内容仍未验证（GDI BitBlt 边界）；100% DPI 实机缩放仍待验；共享屏幕已 ~0.33–0.38 s，暂不继续压缩。下一片候选 006（全系统划词）。

## 2026-12-18 · 005 收尾回归：选区缩放预览显示错误纵向内容

- 用时：约 15 分钟（定位根因、修复、单测 / 门禁、release 真机验证、文档与提交）。
- 问题：005 收尾后用户报告（20:45）：首次框选后调整选区大小时，选区内部显示的不是当前框选范围，而是首次画面按比例缩放的内容。
- 根因：`src/ui/region.rs` 的 `paint()` 对选区重绘时把 `StretchDIBits` 的源 Y 设为 `sel.y`。抓屏位图是 top-down DIB（`biHeight<0`），GDI 的 `XSrc/YSrc` 仍从 DIB 底边计数，实际取到源 y = `[h - sel.y - sel.h, h - sel.y)`；目标坐标则按 top-down 正确，尺寸不变，所以表现成选区画面错误纵向平移 / 缩放。X 坐标正常。
- 修复：新增 `preview_source_y(image_height, sel) = image_height - sel.y - sel.h`，仅替换选区那次 `StretchDIBits` 的源 Y（目标 Y 仍 `sel.y`，面积不变）；整幅 dimmed 全图绘制不受影响。新增 `preview_source_y_maps_top_down_selection_from_bottom_origin` 单测。
- 证据：完整 `scripts/check.ps1` → 86 tests passed / `CHECK OK`。release 隔离实测（2560×1600@150%；未关闭用户 debug 实例：使用仅把唯一字符串 `Local\FloatLite.Shell` 等长替换为 `Local\FloatLite.Test1` 的 release 临时副本，按 D025 准备独立数据目录；临时副本不在仓库）：顶部 600×300 选区显示「轨迹 / 上下文」「已同步…」「隔离测试实例…」，拖底边扩为 600×500 后正确新增「新会话」「把问题写在这里。」；选区内画面与选区外暗化背景同 Y 对齐，缩放只改变范围。原始截图 `docs/shots/005-preview-fixed-600x300.png`、`005-preview-fixed-600x500.png`。
- 教训：GDI `StretchDIBits` 的 top-down DIB 只改变目标行方向，源坐标原点仍在底边；新增源 / 目标矩形绘制后必须核对预览与底色同坐标对齐，不能只测最终裁剪结果。

## 2026-12-18 · 006a · 全系统划词：选区捕获与一次性工具条

- 用时：2026-12-18 晚（实现、release 真机验收、排障与文档收尾）。
- 决策：D026（m00039）九条——托盘/悬浮球右键菜单可勾选「划词助手」（默认关闭，`selection.json` 持久化 `version` / `enabled`，不新增全局热键）；006 拆为 006a（本片）与 006b（追问卡片 / 进面板 / 写历史，待开）；006a 的「AI 搜索」不接搜索 API，用当前配置做一次性模型请求（007 再联网）；翻译复用当前主模型，不新增翻译模型配置；TTS 本片不做记 ISSUE-0018；选区上限 8000 字，超过只提示「选区过长（上限 8000 字）」；仅用 UIA 读取选区，不默认读剪贴板，实测后再评估显式兼容模式（ISSUE-0019）；窗口固定记 ISSUE-0020；选区文本只在内存、不写日志/配置/历史/临时文件，单次动作不写历史、不开面板（「去配置」除外），工具条/结果窗不抢焦点，Esc/外部点击关闭并取消请求，只有点「复制」才写 `CF_UNICODETEXT`（1.5 秒后只恢复工具条状态，不回读/还原剪贴板）。
- 交付：新增 `src/core/selection.rs`（限制 / 布局 / 按钮命中 / 提示词 / 消息体纯函数 + 12 tests）、`src/selection/{mod,settings,capture,ai}.rs`（控制器与钩子、`selection.json`、UIA TextPattern 捕获线程、一次性流式请求线程）、`src/ui/selection.rs`（原生无焦点工具条与结果窗，GDI 自绘 + 滚轮）；`src/app.rs` 接入托盘勾选、事件、定时器与 shutdown；`src/events.rs` 新增 `Selection*` 与 `ToggleSelection` / `OpenConfig` 事件；`src/core/protocol.rs` / `src/panel_host.rs` / `src/panel_child.rs` / `frontend/src/App.vue` / `env.d.ts` 增加 `OpenConfig`（面板未打开先打开，就绪后直接进 AI 配置页）；`src/ai/engine.rs` 仅将 5 个辅助函数改为 `pub(crate)` 供划词请求复用；`Cargo.toml` 增加 `Win32_UI_Accessibility`、`Win32_System_Ole`；`docs/decision-log.md` D026、`docs/issues/0018-selection-tts.md` / `0019-selection-clipboard-compat.md` / `0020-window-pin.md` 及索引、`SLICES.md`、`SPEC.md`、`README.md`、`TROUBLESHOOTING.md`、`AGENTS.md`。
- 结果：完整 `scripts/check.ps1` 退出 0 → 103 tests passed / `CHECK OK`（fmt、clippy、前端 typecheck + build、release 构建 16.54 s）。release 真机验收（2560×1600@150%，`scripts/test-launch.ps1 -Keep` 隔离目录 `%TEMP%\FloatLite-test-006a`，真实 `config.json` + Windows 凭据管理器密钥，D025）：
  - 记事本（`RichEditD2DPT`）与 Edge（Chromium）拖选后约 120 ms 出现工具条；选区顶 472、工具条底 460（150% 下 12 物理 px = 8 逻辑 px）；按钮顺序 AI 搜索 / 翻译 / 总结 / 复制；点击后前台仍是记事本，未抢焦点；Esc（低层键盘钩子，合成 `Shortcut("esc")` 也生效）与外部点击收起；点击工具条/结果卡不触发重新捕获；选中前后剪贴板保持哨兵 `SENTINEL-CLIPBOARD-DO-NOT-TOUCH` 不变。
  - 真实配置流式：AI 搜索（模型知识，不接搜索 API）、翻译（中文→英文、英文→中文）、总结正常显示；不打开面板、测试目录无 `history`、日志 353 行检索无选区文本/提示/结果；日志仅 `selection: ai <action> started|done`。
  - 加载态（结果卡流式「生成中…」）、错误（临时把隔离测试 config 的 `base_url` 改为 `http://127.0.0.1:9` → 「AI 搜索失败 / 无法连接到接口地址」+ 重试，恢复备份后重试成功）、未配置（删除隔离测试 `config.json` → 「尚未配置 AI / 填写接口地址、模型和密钥后可用」+ 去配置，点击打开面板 AI 配置页并收起工具条/卡片）、复制（写剪贴板，工具条显示「已复制 | 已复制到剪贴板，1.5 秒后恢复」，约 1.5 s 恢复四按钮）均实测；测试配置已从备份恢复。
  - 9000 个 `a` 选区（Edge 页面）→ 日志 `selection: captured too long chars=9000`，只显示「选区过长（上限 8000 字）」，无请求/无面板/无历史；证据 `docs/shots/006a-too-long.png`。
  - 托盘/悬浮球右键菜单「划词助手」可勾选、默认关闭、`selection.json` 在 `{"enabled":true,"version":1}` / `{"enabled":false,"version":1}` 间切换，`-Keep` 重启保持；无新全局热键。
  - 内存（release 隔离实例，`mem.ps1`，工具条/结果卡关闭后）：空闲壳（启用划词、无面板）1 进程、`webview2=0`，WS 21.59 / Private 3.07 MB；工具条显示 21.61 / 3.09 MB；结果卡打开 27.79 / 4.30 MB（另一次 27.29 / 4.63 MB）。005 空闲为 11.53 / 1.71 MB，升高归因于 UIAutomation 与钩子/选区模块加载，记为观察项。
  - 证据截图：`docs/shots/006a-{tray-menu,tray-menu-off,result-search,result-translate,result-translate-en,result-summarize,toolbar-copy,result-streaming,result-error,result-unconfigured,open-config,too-long}.png`。
- 排障与教训：
  1. 结果卡正文曾每字一行：`GetTextExtentExPointW` 的最后一个参数 `lpsize` 不能传 NULL（传 NULL 调用失败、`fit=0`，wrap 退化为每次 1 字符）；改传 `&mut SIZE::default()` 后正常。
  2. Esc 不能用 80 ms `GetAsyncKeyState(VK_ESCAPE)` 轮询捕获（合成/极短按键会漏）；改为随 enabled 安装 `WH_KEYBOARD_LL`，只认 `WM_KEYDOWN/WM_SYSKEYDOWN` + `vkCode == VK_ESCAPE`，回调只入队 `Event::SelectionEscape`。
  3. 截图证据先核对裁剪区域是否覆盖内容：曾把结果卡左侧文字区裁掉而误判「结果卡空白」；`PrintWindow` 对 DPI-unaware / 分层窗口会得到虚拟化尺寸或裁切，不适合做证据；Windows-MCP 截图 `save_path` 是 1728×1080 下采样（物理 2560×1600 的 0.675 倍）。
  4. Edge 测试中点击/拖选偶尔多开 Bing 搜索标签页：关闭划词助手（不装钩子、日志仅 `selection: disabled`）后用同一自动化拖选仍复现（7→8 tabs），且标题选区两个工具条不重叠时不出现；判定为 Edge / 自动化测试环境行为，不算本片缺陷。Windows 11 记事本 Rewrite 圆形按钮与 Edge 自带选区工具条可能遮挡我们的工具条（`WindowFromPoint` 证实命中仍是 `FloatLiteSelectionToolbar`）；真机证据已改用 Edge 长文本页避开遮挡。
  5. 启用划词后空闲内存高于 005，主要是 UIAutomation / 低级钩子相关模块加载；本次只做单次采样，未做长时间泄漏测试。
- 遗留：ISSUE-0001（open，面板内存）；ISSUE-0011/0012/0013/0017（deferred）；新增 ISSUE-0018（TTS）、0019（剪贴板兼容模式，Notepad/Edge 已实测 UIA 可用，Office/VS Code/终端等未测）、0020（窗口固定），均 deferred。已知小限制：无状态机单独单测、未实现轻阴影、工具条贴顶回退到下方时 caret 仍朝下、滚轮依赖系统悬停滚动、仅测 2560×1600@150% 单屏与两个应用；006b（追问卡片 / 进面板 / 写历史）待开。

## 2026-12-19 · 006b · 全系统划词：追问卡片与进面板 / 写历史

- 用时：未精确计时（实现、排障、release VM 真机验收、文档收尾，跨 2026-12-18 晚至 12-19）。
- 决策：D028——工具条 5 按钮（`AI 搜索 / 翻译 / 总结 / 追问 / 复制`，分隔线在「追问」前）；追问卡为原生窗口 `FloatLiteSelectionAsk` + 子 EDIT（出现不抢焦点、点击输入才聚焦、Esc/外部点击关闭并释放选区与输入）；选区引用预览最多 200 字符，问题 trim 后 1–2000 字符、选区 ≤8000 字（超限在卡内报错不发送不截断）；发送走内存 `pending_ask` → `ShellToChild::StartAsk` → `--panel` 的 `window.__floatliteAsk` → 前端 `AiRequest::Ask` → `AiEngine::start_ask`；新会话 `origin=selection_ask`、标题 `追问：<问题前 20 字>`、用户消息 `选中的这段“<选区>”，<问题>`，复用当前主模型流式；未配置先落 AI 配置页（不建会话），生成中前端 guard 提示先停止、不排队不打断；单次动作仍不入历史/不进面板；旧历史无 `origin` 按普通会话。
- 交付：
  - `src/core/selection.rs`：`ToolbarButton::Ask`、`ASK_HEIGHT`、5 按钮布局与命中（分隔条位置）、`ask_prompt` 校验/模板（选区 >8000、问题 >2000、空问题）；测试更新/新增。
  - `src/ui/selection.rs`：`create_ask_window` / `create_ask_edit`（`FloatLiteSelectionAsk`，EDIT 多行 + cue banner）、`ask_wndproc`（发送按钮/CTLCOLOREDIT）、`paint_ask`、`apply_ask_region`、`show_ask/hide_ask/ask_text/ask_is_visible`，`contains_point` 覆盖追问卡与 EDIT；`ToolbarButton::Ask` 图标；工具条 Normal 分隔线在「总结」与「追问」之间。
  - `src/events.rs`：`SelectionAskRequest { selection, question }`（Debug 仅字符数）、`Event::SelectionAskSubmit` / `SelectionAsk(SelectionAskRequest)`；`src/selection/mod.rs`：追问状态（`ask_open` / `ask_error`）、`open_ask`、`handle_ask_submit`、Ctrl+Enter（`WH_KEYBOARD_LL` 只入队）、`render` 分支、`preview_text` 200 字、`dismiss` 释放。
  - `src/app.rs`：`pending_ask: Option<SelectionAskRequest>`、`begin_ask`、`try_deliver_pending_ask`；Ready / open_panel 后下发，关闭/失败/退出/开始截图时丢弃。`src/panel_host.rs`：`start_ask`。`src/panel_child.rs`：`pending_ask`（未 visible/frontend_ready 时暂存）、`start_ask` / `try_start_ask`、`window.__floatliteAsk`（`serde_json` 转义）。
  - `src/core/protocol.rs`：`ShellToChild::StartAsk` 编解码/严格键/上限校验（8000/2000）与测试。`src/ai/protocol.rs`：`AiRequest::Ask`（严格键、Debug 脱敏）。`src/ai/history.rs`：`SessionOrigin::SelectionAsk`（`selection_ask`）、可选 `origin` 旧文件兼容、`create_session_for_ask(question)`（标题前缀「追问：」）；`src/ai/engine.rs`：`start_ask`（active → error send；`ask_prompt`；`require_ready`；建会话、写 user 消息、`begin_generation`）。
  - 前端：`frontend/src/lib/ai.ts`（`SessionOrigin`、`origin`、`ask` 请求）；`frontend/src/store/ai.ts`（`startSelectionAsk`：未配置 `openConfig`、忙提示、清视图、`sendPending`、发 `ask`）；`env.d.ts`（`__floatliteAsk`）；`App.vue`（注册/卸载、标题栏 `.brand-origin`「划词追问」）；`HistoryView.vue`（`.origin-badge` 徽标）。
  - 文档：`SPEC.md`（已完成 + 验收记录/偏差）、`SLICES.md`、`LOG.md`、`README.md`、`AGENTS.md`、`docs/decision-log.md` D028、`docs/issues/README.md`、`TROUBLESHOOTING.md`、证据 `docs/shots/006b-*.png`。
- 结果：完整 `scripts/check.ps1` 退出 0 → 108 tests passed / `CHECK OK`（release 43.59 s）；`-SkipInstall -Fast` → 108 tests FAST OK。release VM 真机验收（D027；guest Windows 11 2258×1360@96 DPI，数据目录 `C:\Users\tester\AppData\Local\FloatLite`，真实 config + Windows 凭据，`selection.json` enabled=true）：
  - 工具条 5 按钮（`006b-toolbar-5buttons.png`）；记事本拖选 (300,304)→(660,304) 点「追问」→ 卡片显示「追问 / 计入历史 / 选区预览 / 输入框 / 原文引用会一并带入面板 / Ctrl ↵ 发送 / 发送」（`006b-ask-card.png`）；打开卡片后前台仍为 Notepad（`fg_class=Notepad`）；Esc / 点记事本外部均可关闭。
  - 输入「这句话是什么意思？」Ctrl+Enter 发送：日志 `selection: ask dispatched`，面板打开并流式回答（`006b-ask-panel.png`）；历史 `history\1a28dcd51de1a500.json`：`origin:"selection_ask"`、`title:"追问：这句话是什么意思？"`、user content `选中的这段“selection assistant test: The quick brown fox ”，这句话是什么意思？`；面板内继续「请再简短一点」得多轮，`messages=4`；标题栏与历史列表显示「划词追问」（`006b-history-badge.png`、`006b-multiturn.png`）；Ctrl+Shift+Space 隐藏后再显示仍恢复该会话。
  - 剪贴板哨兵 `SENTINEL-006B-DO-NOT-TOUCH`：拖选→追问→输入「请简单解释一下」→发送按钮；发送前后剪贴板均不变；日志 `ipc: Ai(Ask { selection_chars: 42, question_chars: 7 })`，新增历史 `1a28ddbd03f1b640.json` 993 B。
  - 单次动作：再拖选点「AI 搜索」结果卡流式返回，history 仍只有 1 个 ask 会话且 `messages=4`，未打开面板；Esc 可关结果卡。日志检索 `quick brown|这是划词|请再简短|选中的这段` 命中 0。
  - 生成中 guard：面板先发长请求（5000 字以上长文）生成中，从记事本追问并发送：日志 `selection: ask dispatched` 后没有 `ipc: Ai(Ask ...)`，原长文继续流式、未新建会话、无新 ask 历史；未截到 toast。
  - 未配置：`LOCALAPPDATA=C:\FloatLiteTest\NoCfg`（仅预置 `FloatLite\selection.json` enabled=true）拖选→追问→输入「解释一下」→Ctrl+Enter：面板直接落「AI 配置」屏并提示「请先完成 AI 配置（接口地址、模型和密钥）」；无 history 文件（`006b-unconfigured-config.png`）。
  - 内存（guest，仅 floatlite 与 `--webview-exe-name=floatlite` 的 msedgewebview2）：空闲 1 进程 WS 12.09 / Private 1.90 MB；工具条 20.55 / 2.95；追问卡 20.88 / 2.87；面板 7 进程 323.57 / 95.62 MB。
  - 证据截图：`docs/shots/006b-{toolbar-5buttons,ask-card,ask-card-typed,ask-panel,history-badge,multiturn,unconfigured-config}.png`。
- 排障与教训：
  1. Windows-MCP `Type` 在 WebView2 面板输入框上实测失败并读回旧剪贴板哨兵（把 `SENTINEL-006B-DO-NOT-TOUCH` 贴进输入框）；长文本改用显式 `Clipboard set` + `Click` 聚焦 + `Shortcut("ctrl+a")` / `backspace` / `ctrl+v` / `enter`。记录于 TROUBLESHOOTING。
  2. 记事本拖选已选中的文本会移动/拖动文字；每次重新拖选前先点空白处清选区。
  3. `Stop-Process` 后 guest 仍有其他 `msedgewebview2`（Widgets/SearchHost）；统计内存/确认退出需按 `--webview-exe-name=floatlite` 过滤。
  4. 生成中防重入在 VM 不易截 toast；用日志「有 `selection: ask dispatched`、无对应 `ipc: Ai(Ask ...)`、当前会话继续且历史不新增」联合证明前端 guard 生效。
- 遗留：ISSUE-0001（open，面板内存）；ISSUE-0011/0012/0013/0017/0018/0019/0020/0021（deferred）；006b 已完成。已知小限制见 SPEC「偏差与未覆盖」。下一片候选 007。

## 2026-12-21 · 006c · 划词助手返工：工具条、结果卡、底部追问与速度

- 用时：2026-12-19 设计定稿（D029），2026-12-21 实现与 VM 验收。
- 结果：完成，tag `slice-006c`；133 个单元测试（core selection + selection_cards 35 个），完整 `scripts/check.ps1` 退出 0 → `CHECK OK`（release 44.45 s）。
- 设计：`frontend/design/screens/selection-v2.html` SEL2-1…SEL2-11 与 `frontend/design/preview/screen-selection-v2.png`；视觉板 `docs/shots/006c-design-{top,mid,bot,board}.png`。
- 交付：
  - 工具条 4 按钮 `AI 搜索 / 翻译 / 总结` + 分隔条 + `复制`（删除「追问」入口与 `FloatLiteSelectionAsk` 窗口类；仅保留 `FloatLiteSelectionToolbar2` / `FloatLiteSelectionResult2`，`src/ui/selection.rs`）；无焦点、按 DPI 缩放。
  - 结果卡 v2（420 宽、最大高 560）：header 站点标记 + 标题 + 复制 / 重转（生成中为停止）/ 关闭；骨架 +「正在思考… 已用时 Ns」与 ≥8 s 脚注；流式正文；停止保留已生成内容；失败 / 未配置卡内按钮（重试 / 去配置），未配置走 `OpenConfig` 落面板 AI 配置页；底部 footer 追问输入（1–2000 字，空输入禁用，生成中隐藏）。
  - 翻译：词典卡（词头 / 英美妙音标 / 词性 / 释义 / 搭配 / 例句）与句段对照卡；语言为「自动检测 → 中文（简体）」（中文选区默认 English），菜单 4 项可切换并立即重译，不持久化目标语言；目标语言仅元数据。
  - 总结 3–5 点 +「结论」takeaway；AI 搜索轻排版（段落 / 粗体 / 列表 / 行内代码，无原始 Markdown 标记）+「以上内容来自模型知识，未联网检索。」脚注。
  - 上下文模式：`selection.json` 新增 `context_mode`（旧文件缺字段按 `smart`）；`smart` 用 UIA 前后文各 ≤500 字并标注「已带入上下文」，无前后文显示「严格选区」；chip 菜单切换立即重跑并持久化；`strict` 仅选区。
  - 追问交接：`ShellToChild::StartAsk { prompt, answer, question }` 经 `window.__floatliteAsk` → `AiRequest::Ask`；`AiEngine::start_ask` 新建 `origin=selection_ask` 会话（标题「划词追问：…」，`src/ai/history.rs:399`），首次提示词 + 沿用卡片首次回答不重生成，再追加问题并流式回答；单次动作仍不写历史；面板 `selection_ask` 徽标与来源标记；面板忙时壳侧 `ai_busy` guard 拦下（输入保留 + 行内提示）。
  - 速度与可观测：每动作日志 `click_ms / capture_ms / request_ms / headers_ms / first_reasoning_ms / first_content_ms / total_ms` 与 `thinking=off|none`（无正文）；翻译 / 总结 / 搜索请求带 `enable_thinking:false`，服务 422 拒绝时自动去掉该字段重试并进程内缓存；请求不新建线程。
  - 交互修复：工具条 / 结果卡层窗口按扩展阴影边距定位与命中（`show_toolbar` / `show_result` 的 `screen_rect`、`hit_button(x-ml, y-mt)`、`Layout::hit` 菜单优先）；语言 / 上下文菜单打开时隐藏 footer EDIT 子窗口（`hide_edit_window`）；标题省略号宽度（`natural +16.0`）；header 复制图标绘制。
  - 面板启动：`STARTUP_TIMEOUT` 10 s → 30 s（`src/app.rs:61`）；失败兜底态（`open && host.is_none()`）下 `open_panel` 重建子进程，`open_config_panel` / `begin_ask` 统一走该路径（修复失败兜底后底部追问 / 去配置静默丢失）。
- 实测证据（2026-12-21，release，VM 2258×1360@96 DPI，真实配置 + Windows 凭据，D027）：
  - 门禁：完整 `check.ps1` → `133 passed; 0 failed`、release 44.45 s、`CHECK OK`；`-SkipInstall -Fast` → `FAST OK`。
  - 翻译 / 语言：`006c-translate-dict.png`、`006c-translate-zh-en.png`（中文选区→English）、`006c-translate-lang-menu.png`、`006c-translate-ja.png`（菜单切日本語重译；`selection.json` 不变）。日志真实 API `headers_ms` 449–689、`thinking=off`。
  - 上下文：`allocate` 所在行1 Smart `captured chars=8 context_before=18 context_after=43`，chip「已带入上下文」；独立行2 为 0/0「严格选区」；chip 菜单 strict→smart 立即重跑并写 `{"context_mode":"smart","enabled":true,"version":1}`（`006c-toolbar.png`、`006c-toolbar-context.png`、`006c-translate-dict.png`）。
  - 总结 / AI 搜索：`006c-summary.png`（4 条要点 + 结论框）、`006c-ai-search.png`（轻排版 + 未联网脚注）。
  - Loading / 停止 / 失败 / 未配置（主机 mock `/slow/`、`/stream/`、`/fail/`，config 临时切换后恢复）：`006c-loading.png`（骨架 + 已用时 1.2 s）、`006c-loading-8s.png`（8.7 s + 首字等待较久脚注）、`006c-streaming.png`、`006c-stopped.png`（停止保留内容、composer 出现）、`006c-fail.png`（HTTP 500 + 重试）、`006c-unconfigured.png`（缺配置 + 去配置）→ `006c-config.png`（面板 AI 配置页）；`/thinkingreject/` 422 时日志 `enable_thinking rejected, retrying without flag`，二次动作直接无字段（`thinking=none`）。
  - 追问进面板：开始新会话，history `1a296efd32152c0.json` 1937 B，`origin=selection_ask`，4 条（首次提示词 / 首次回答 / 追问 / 追问回答）；`006c-panel-ask.png`、`006c-history.png`（徽标与旧「追问：…」会话兼容）、`006c-panel-multiturn.png`（继续多轮至 6 条，`Ai(Send { session_id: Some("1a296f9661f52c1"), text_chars: 12 … })`）、`006c-panel-restore.png`（隐藏后点悬浮球恢复）、`006c-busy.png`（面板 mock 慢生成时卡片追问被拦，输入保留 +「正在生成中，请先停止当前回复」，history 不新增，无 `Ai(Ask)` 日志）。
  - 复制：剪贴板哨兵 `SENTINEL-006C-3` 在拖选、总结、底部输入 / 发送前后不变；点工具条复制写入选中文字并显示 toast（`006c-copy-toast.jpg`，`COPY_RESTORE = 1500 ms`），header 复制图标得到完整结果并变绿勾。
  - 焦点 / 关闭：卡片显示期间前台窗口仍为 Notepad；Esc / 点击外部关闭卡片与工具条；>8000 字显示「选区过长（上限 8000 字）」无按钮（`006c-toolong.png`）；日志检索选区 / 问题 / 正文关键词 0 命中。
  - 内存（floatlite + msedgewebview2 子进程树）：空闲壳 1 进程 WS 11.15 / Private 1.68 MB；工具条（UIA 已加载）19.78 / 3.19 MB；结果卡 25.80 / 4.16 MB；面板 8 进程 323.24 / 94.55 MB（shell 26.43/4.34，panel child 23.03/3.78）。
  - 证据截图：`docs/shots/006c-*.png`（工具条、翻译、语言菜单、总结、搜索、bottom composer、loading / 8 s、streaming / stopped、fail / unconfigured / config、copy toast、panel ask / restore / history / multiturn / busy、toolong）。
- 排障与教训：
  1. 分层窗口含透明阴影边距：`UpdateLayeredWindow` 必须用扩展后的窗口矩形定位，鼠标命中要把客户区坐标减去 margin；`Layout::hit` 中菜单命中要先于 chip / 语言行（否则菜单项被语言行截走）；EDIT 是独立子窗口，浮在结果窗之上，菜单打开时必须隐藏它。这些均记录于 TROUBLESHOOTING。
  2. VM 经 Windows Update 升级 WebView2 152→159 后，`--panel` 冷启动 `child initialized` 7.7–19 s，原 10 s `STARTUP_TIMEOUT` 稳定超时；临时设 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` 旧版与全新 `WEBVIEW2_USER_DATA_FOLDER` 均未能低于 10 s，排除 profile 损坏，判断为更新期 CPU / IO 与本机冷启动慢。决定放宽到 30 s 并记录 D030。
  3. 面板启动失败兜底（Quick QW-3）保留 `open=true` 但 `host=None`，导致之后 `open_panel` / `open_config_panel` / `begin_ask` 静默 no-op（追问卡片关闭却无面板 / 无日志）；已统一为失败态可重建子进程。
  4. guest 上用 PowerShell `SendKeys` 直接键入 ASCII 到 WebView2 composer 无效（placeholder 仍在）；点击输入框 + `Set-Clipboard` + `SendKeys "^v"` 再 `{ENTER}` 成功。记事本拖选用 `SetCursorPos` + `mouse_event(2/4)`（终点必须在文本区）比 Windows-MCP Move 可靠。
  5. 真实模型响应 1–2 s 时在 300 ms 间隔连续截帧抓不到 Loading 帧，需用主机 mock 慢 SSE（`/slow/` 10 s、`/stream/` 0.6 s 后 40 片）配合日志 `headers_ms` / `first_content_ms` 验收。
- 遗留：ISSUE-0001（open，面板内存）；ISSUE-0018（deferred，朗读与换声音已排为下一片 006d，设计 D029）；ISSUE-0019/0020 deferred；ISSUE-0021 部分解决（006c 工具条 / 结果卡 / 追问视觉重做完成，005 覆盖层与快窗视觉仍在台账 deferred）。已知偏差见 SPEC「偏差与未覆盖」：真实中文 IME 组合期回车未实测、发送按钮未单独点击、高 DPI 未复测、前端忙 toast 未截。下一片候选 006d。

## 2026-12-21 · 006c 收尾 · ISSUE-0023 / ISSUE-0022 修复（待用户复测）

- 结果：VM 基线复现 → 修复 → VM release 复测通过，等待用户复测确认后关闭两个 issue。
- ISSUE-0023（结果卡重绘卡顿）：
  - 基线（006c release，pid 6544）：流式期间注入鼠标 p95 316 ms / max 321 ms，悬停「停止」p95 326 ms；`SendMessageTimeout(result, WM_NULL)` 主线程 stream max 1014.3 ms（超时），>20 ms 15 次 / >50 ms 3 次 / >100 ms 2 次；进程 user 3.95 s + sys 5.83 s（3.85 s 内）。主机微基准 `present` 24.66 ms/帧（3 SDF + 每条阴影一次 `norm_cdf`）。
  - 修复：`src/ui/selection.rs` 新增 `PaintBuffer` 复用内容/输出 DIB、`FontSet`、`ShadowMask`（cov/outside 预计算覆盖率表）；`present` 改查表合成；流式高度增长只重算底部受影响行（`ShadowMask::rebuild_rows`，3.5σ + 2 px 截止），只清活动行；`round_border` 只画四边带；单测 `ui::selection::tests::shadow_mask_incremental_rows_match_full_build`。`src/selection/mod.rs`：`WH_MOUSE_LL`/`WH_KEYBOARD_LL` 移到独立线程只入队并 `PostThreadMessageW` 唤醒主线程；流式 delta 不每 token 同步重绘，改脏标记 + 80 ms UI 定时器合帧；悬停无变化跳过。
  - 修复后（release 2145792 B，guest pid 14264，去插桩）：stream 鼠标 n=19 mean 11.97 / p95 36.22 ms；stream-close p95 29.71；stream-stop p95 25.50；done-close p95 6.06；done-copy p95 8.0；done-retry p95 10.72；主线程 `WM_NULL` n=312 p50 0.92 / p95 8.45 / p99 31.87 / max 41.07 ms，stream p95 26.07 / p99 39.82，>20 ms 7 次 / >50 ms 0 / >100 ms 0；进程 user 0.31 s + sys 1.08 s，mean 7.8% / peak 183.1%；内存结果卡完成态 WorkingSet 32.3 MB / Private 13.2 MB / Handles 380。
- ISSUE-0022（工具条/结果卡视觉）：
  - 定位：GDI 探针显示 `Segoe UI Variable Text` 链接中文 16 px/字（比 13 px 假设宽 1.23×，导致结果卡正文被裁切）；`CLEARTYPE_QUALITY` 32bpp DIB + ULW 产生彩边；图标 1 px GDI 折线/箭头与胶囊底边有 0.5 px 缝。
  - 修复：`ui_face_name()` 改为 `Microsoft YaHei UI` → `Segoe UI` → `Segoe UI Variable Text`；`FontSet::new` / `create_edit_font` 改 `ANTIALIASED_QUALITY`；`font_spec` 对齐设计稿（Tool 12/500、Toast 11.5/500、Chip 10.5/500、Button 12/500）；`Draw` 全改逐像素 SDF 灰阶 AA（`paint`/`round`/`round_border`/`stroke`），图标按 `selection-v2.html` SVG 重写；caret 改 9×9 旋转方块与胶囊边框一体（阴影 mask 同步为胶囊 ∪ 旋转方块）。
  - 实机截图：`docs/shots/006c-0022-toolbar-fixed.png`（3×）、`006c-0022-result-fixed.png`（1.5×）、`006c-0022-header-fixed.png`（2.2×）；正文不裁切、灰阶 AA、图标平滑、caret 融合；窗口/命中区尺寸不变。
- 门禁：完整 `scripts/check.ps1 -SkipInstall` → 134 tests passed，release 23.96 s，`CHECK OK`；临时插桩与临时 bench 已删除。
- 环境：VM 桥接经 guest 第二地址 `192.168.196.220/24` 恢复（主机 WLAN `192.168.196.103/24`，旧 `10.169.*` 不可达）；guest 防火墙放行 FL196/FLicmp196；`DEV.md` §7 与 `C:\Users\31484\.dsh\profiles\desktop\cordis.patch.yml` windows-vm-mcp 已同步新地址。VM Windows Update 弹窗「我们为你准备了一个更新」曾抢焦点，已点「别的时间」推迟。
- 遗留：下一片 006d（朗读与换声音，开工重写 `SPEC.md`）。

## 2026-12-21 · ISSUE-0022 / ISSUE-0023 关闭与结果卡换行反馈

- 结果：用户自行复测确认 ISSUE-0022（工具条/结果卡视觉）与 ISSUE-0023（结果卡重绘卡顿）已解决；按约定删除两个 issue 文件、从 `docs/issues/README.md` 索引移除，并同步 `AGENTS.md` 台账与测试数（134）。
- 新反馈：用户发来结果卡截图，指出小卡片中文字分行/右侧截断仍有问题；已与用户确认现象为“长句右侧被裁切、换行断点错”，新建 `ISSUE-0024`（open，证据 `docs/shots/006c-0024-wrap-clipped.png`）。用户要求本轮不修代码，留待后续处理（对话已较长）。
## 2026-12-21 · ISSUE-0024 修复 · 结果卡长句右侧裁切 / 换行错位（待用户复测）

- 根因：`src/ui/selection.rs` 折行用启发式 `estimate_width`（拉丁 0.55–0.58×字号），实际绘制用 GDI `DrawTextW` 真实字宽，数字 / 大写 / 粗体累计超出内容宽后右侧被裁。
- 修复：`src/ui/selection.rs` 新增按 DPI 缓存的 `TextMetrics`（`CreateCompatibleDC` + `DrawTextW(DT_CALCRECT|DT_SINGLELINE|DT_NOPREFIX)`，`Drop` 里 `DeleteDC`）、`measure_width(dpi, font, text)`、`token_width(...)`；`wrap_runs`、`compute_layout`、`card_height_logical`、Builder（paragraph / bullet / action button / chip / title / lang row）全部改按真实字宽折行与排版；正文与结论框最大宽 `(width - indent - 2.0).max(24.0)`。GDI 创建失败回退旧估算法。
- 单测：新增 `wrapped_summary_lines_fit_measured_content_width`（96/120/144/192 DPI 每行不超内容宽）、`wrap_runs_splits_long_bold_latin_by_measured_width`（BodyStrong 长串 W）；136 tests。
- 门禁：完整 `scripts/check.ps1` 退出 0 → 136 passed、release 52.85 s、`CHECK OK`。
- VM release 实测（2026-12-21，2258×1360@96 DPI，真实配置）：记事本 3 行 210 字选区（含 `25–40 ms`、`86%`、`Windows 11 VM`、`CPU / UI / CF / VM`）→ 总结结果卡 5 条要点 + 结论框，全部在内容宽内换行、右侧无裁切；截图 `docs/shots/006c-0024-wrap-fixed.png`（全屏）与 `006c-0024-wrap-fixed-card.png`（卡片裁剪）。
- 排障：① Windows-MCP `Click` 点工具条按钮未触发（坐标落在按钮右缘 / 间隙），用 guest 端 `SetProcessDPIAware` + `SetCursorPos` + `mouse_event(2/4)`（`C:\FloatLiteTest\vmclick.ps1`）在总结按钮中心 (745,241) 成功；② 主机 WLAN 地址从 `192.168.196.103` 变为 `10.169.146.124`，guest 系统代理仍指向旧地址导致 AI 请求超时，更新 guest `HKCU\...\Internet Settings` 的 `ProxyServer` / `ProxyOverride` 后重试成功（真实 API headers 1228 ms / total 约 2.2 s）；③ guest 截图用 `vmctl.ps1 shot -Local` 取全分辨率（Windows-MCP Screenshot 预览为 1693×1020）。
- 关闭：2026-12-21 用户指示删除已完成问题后删除 `docs/issues/0024-selection-result-text-wrap.md` 与索引项；下一片 006d。
## 2026-12-21 · 006d · 朗读与换声音

- 用时：2026-12-21（同日完成，跨多轮会话；含 VM HDAudio 声卡修复、guest 本地 mock 卡实测与清理）。
- 结果：完成，tag `slice-006d`；143 个单元测试，完整 `scripts/check.ps1` 退出 0 → `CHECK OK`（release 27.20 s）。删除 `docs/issues/0018-selection-tts.md` 与索引项。
- 交付：
  - 工具条第 5 按钮「朗读」（宽 368 逻辑，`[82,66,66,66,66]`；`AI 搜索 / 翻译 / 总结 + 分隔条 + 复制 / 朗读`），朗读中同位置等宽变「停止」+ 方块图标；右键打开声音菜单。
  - `src/tts/mod.rs`：主线程 COM STA 按需 `SpVoice`；SAPI 桌面（`SPCAT_VOICES`）+ OneCore（`HKLM\SOFTWARE\Microsoft\Speech_OneCore\Voices`）枚举，`SetVoice` 验证，按去 ` Desktop` 名 + 语言去重；自动按 `mostly_chinese` 选 zh*/en*，找不到取第一个；`SPF_ASYNC|SPF_IS_NOT_XML` 朗读，停止 `SPF_PURGEBEFORESPEAK` 并释放，`GetStatus` 见 `SPRS_DONE` 释放；日志只记 `tts: start/done/stop voice=... mode=... duration_ms=...`，不记正文；不常驻 COM/线程/进程。
  - `selection.json` 新增 `voice_id`（null=自动；旧文件缺字段按 null；未知 key 仍拒绝）；声音菜单独立无焦点分层窗口 `FloatLiteSelectionVoiceMenu`（标题「朗读声音」、自动选择 + 推荐 badge、声音名 + 语言标签 +「· 系统声音」、footer；空列表提示「系统没有可用的朗读声音」；工具栏下方/结果卡下方夹紧工作区，纳入 `contains_point`）。
  - 结果卡 header 喇叭（完成态 Answer 显示；左键读 `display_answer` 纯文本并变停止，右键开声音菜单；加载/流式/错误/未配置不显示）；词典词头/音标行/译文各一个小喇叭（词头读单词；音标读词头并强制英文自动；译文读释义文本，不含词性/搭配/例句）；句段翻译只有 header 喇叭；一次一个会话，新朗读先停旧的。
  - 提示：fallback「所选声音不可用，已回退自动选择」/ NoVoices「系统没有可用的朗读声音」/ Failed「朗读失败，请稍后重试」；`speech_result_notice` 统一映射 + 单测；有卡片显示在卡片底部，无卡片为工具条上方 toast（约 2.4 s）。
  - 停止触发：再点停止、Esc、关闭卡片/外部点击/dismiss、选区变化、开始新 AI 动作、新朗读、退出 shutdown/Drop；读完自动复位并重绘。
- 实测证据（2026-12-21，release，VM 2258×1360@96 DPI，HDAudio 声卡，guest `%LOCALAPPDATA%\FloatLite`；卡片场景用 guest 本地 mock，测后已恢复真实 config）：
  - VM 枚举 4 个声音：Microsoft Huihui 中文（简体）（桌面）、Microsoft Zira English (United States)、Microsoft Kangkang 中文（简体）、Microsoft Yaoyao 中文（简体）（OneCore 声音经 SetVoice/Speak 可用）；`docs/shots/006d-voicemenu.png`。
  - 选区朗读：默认自动（voice_id=null）英文选区 → Zira `tts: start ... mode=selected`、`done duration_ms=4435`；中文选区 → Huihui `start 14:25:26.505 mode=selected`；手动 Huihui 再点停止 `stop duration_ms=3135`；`006d-toolbar.png`、`006d-speaking.png`、`006d-huihui-speaking.png`。
  - 声音菜单与持久化：点 Huihui 后 `selection.json` 写 `voice_id=...HUIHUI...`；重启（`selection: enabled` 14:05:01）后首次朗读仍 Huihui；点自动写 `voice_id:null`；`006d-cardvoicemenu.png` 为结果卡右键菜单。
  - 结果卡/词典：`006d-dictcard.png`（词头/音标/译文喇叭）、`006d-cardspeaking.png`（header 变停止）、`006d-sentencecard.png`（仅 header 喇叭）；新朗读停旧日志 `stop duration_ms=13608` → `start ...`；音标喇叭英文自动 Zira（`done 1505 ms`），词头/译文 Huihui；再点同一喇叭 `stop duration_ms=882`。
  - 停止：关闭卡片 `stop ... duration_ms=986`（14:11:57）；Esc/选区变化日志 `stop 975 ms` / `1909 ms`（`006d-esc.png` / `006d-selchange.png`）；退出 `stop 1306 ms`（14:18:26）→ `shell: shutdown complete` / `shell: exiting`；读完 `done` 自动复位。
  - 回退：注入无效 `TTS_MS_XX-GONE_11.0` 重启 → 工具条朗读 `mode=fallback`、toast `006d-fallback.png`；卡片 header 朗读 `mode=fallback`、卡片底部提示 `006d-cardfallback.png`；无效 id 保留在配置中未改坏。
  - 隐私/资源：全量日志 899 行检索选区/结果关键词（allocate|committee|additional|资金|研发|译文|苹果|分配|摘|新项目|这些）0 命中，仅 `tts: start/done/stop ...`；history 5 个文件测试期间无新增；`mem.ps1` 空闲 11.79/1.96 MB、朗读中 36.15/7.28 MB、停止后 26.64/6.18 MB，`processes=1 webview2=0`；无 SAPI 常驻进程。
  - 门禁：最终 `check.ps1` 退出 0，143 passed / 0 failed / 1 ignored，release 27.20 s，`CHECK OK`；最终 release 已部署 VM 复跑一次选区朗读。
  - 证据截图：`docs/shots/006d-*.png`（toolbar、speaking、huihui-speaking、voicemenu、dictcard、cardspeaking、cardvoicemenu、cardclosed、sentencecard、fallback、cardfallback、esc、selchange）。
- 教训 / 新坑（已写 TROUBLESHOOTING）：
  1. OneCore 声音在桌面 SAPI 枚举之外，需单独枚举并 `SetVoice` 验证；本机 4 声里 3 个是 OneCore。
  2. 主机 WLAN 地址变化导致桥接 VM 的 `vmctl` 不可达；主机非管理员不能加别名 IP，用 VNC + guest 脚本恢复；含 `$_` 的内联 PowerShell 经 vmctl 转义会坏，复杂脚本一律上传 `.ps1`。
  3. guest 上 `Get-Process msedgewebview2` 会看到系统 Widgets/SearchHost 的进程；以 `mem.ps1` 的进程树/`--webview-exe-name=floatlite` 为准。
  4. 无系统声音（NoVoices）在 VM 有声环境无法自然构造，用单测 + 空列表代码路径覆盖；不为验收卸载宿主声音驱动。
  5. `tts: start` 对自动/手动有效声音统一写 `mode=selected`，仅回退写 `mode=fallback`（与 SPEC 早期“可带 auto/fallback”字面略有差异，行为一致）。
- 遗留：ISSUE-0018 已删除；ISSUE-0024 已按用户 2026-12-21 指示删除；007 联网搜索、008 工具调用待开；高 DPI 与无系统声音硬件移除未实测。

## 2026-12-22 · 007a · 上下文轻量显示

- 用时：2026-12-21～2026-12-22（跨多轮会话；含 VM 无 WebView2 DOM 下的驱动调试、配置芯片持久化复测、release 二进制哈希核对）。
- 结果：完成，tag `slice-007a`；149 个单元测试，完整 `scripts/check.ps1` 退出 0 → `CHECK OK`。
- 交付：
  - `src/ai/context.rs`：`estimate_text_tokens`（CJK 约 1 token，ASCII 每 4 字符向上取整）、`is_context_length_error`、上下文超长 → UI 错误「上下文已满，请新建会话继续」+「新会话」；单测覆盖。
  - `src/ai/protocol.rs` / `engine.rs` / `config.rs` / `mod.rs`：`AiEvent::ContextUsage`、`Sync` 加 `context_limit` / `context_usage`、`ConfigSave` 加 `context_limit`；请求默认带 `stream_options.include_usage`；HTTP 400 指向不支持字段时用 `AtomicBool` 去掉字段重试一次并进程内缓存；解析 SSE `usage.prompt_tokens`（含 `choices: []` 尾块）。
  - 每会话内存态 `ContextUsage`（`session_id` / `prompt_tokens` / `request_message_count`），删除 / 清空会话时清除；前端 `src/lib/context.ts`、`App.vue`、`ConfigView.vue`、`store/ai.ts`、`lib/ai.ts`：配置页上下文上限输入与 `8K/32K/64K/128K/清除` 芯片；状态栏指示（有消息时显示）`上下文 N%` / 无上限 `≈ N tokens`，≥70% 黄色、≥90% 红色；明细浮层 4 项 + 服务端实测（上次请求）+ 输入草稿 + 70% 提示与「新建会话」+ 设置上限；Esc / 外部点击 / 切视图关闭。
  - `SPEC.md` 验收记录、README 007a 段、`SLICES.md` / `AGENTS.md` 状态、`docs/FILEMAP.md`（`src/ai/context.rs`、`frontend/src/lib/context.ts`）。
- 实测证据（2026-12-22，release，VM 2258×1360@96 DPI，guest 隔离目录 `C:\FLTest\007a\data`，本地 mock `127.0.0.1:18771`）：
  - 配置持久化：8K → 点 32K → 32768 → 保存写 `config.json` → 重启仍 32768；点「清除」→ 保存移除 `context_limit` → 重启输入为空（`007a-config.png` / `007a-config-clear.png`）。
  - usage 与回退：`/v1`、`/high` 请求 `include_usage=true`；`/reject-usage/v1` 首次带字段被 400 拒绝 → 去掉字段重试成功 → 后续两次均不带（`[true, false, false]`）；日志 `ai: 服务端拒绝 stream_options.include_usage，自动去掉字段重试并缓存`。
  - 界面：`007a-normal.png`（`上下文 ≈15%` + 回复）、`007a-popover.png`（4 项 + 服务端实测 1,234 + 输入草稿（约 13）+ 汇总 ≈1,257 / 8,192 tokens (15%)）、`007a-popover-esc.png` / `007a-popover-outside.png`（关闭）、`007a-config-link.png`（设置上限进配置页）、`007a-warn.png`（76%，黄色 + 70% 提示 + 新建会话）、`007a-newchat.png`（新会话空态）、`007a-no-limit.png`（`≈ 1.3K tokens`，无百分比）、`007a-full.png`（上下文已满 + 新会话）、`007a-danger.png`（93%，红色 + 建议立即新建会话）。
  - 隐私：guest 日志 8524 字节，检索 `你好 / 模拟高 / 第一次 / 第二次 / 触发上下文 / 草稿 / 上下文已满` 0 命中；仅记录面板事件与 include_usage 回退。
  - 证据截图：`docs/shots/007a-*.png`（normal、popover、popover-esc、popover-outside、config-link、config、config-clear、warn、newchat、no-limit、full、danger）。
- 已知偏差：浮层链接文案为「设置上限」；浮层服务端实测行显示精确值，状态栏在收到回复后带本地估算尾部时标 `≈`；无上限显示 `≈ 1.3K tokens`；未单独测内存、未改进程模型；验收用 mock 不代表所有真实供应商。
- 教训 / 新坑（已写 TROUBLESHOOTING）：
  1. WebView2 面板冷启动 8～17 s，固定 sleep 会在原生「正在唤醒面板」快窗上点击 / 粘贴而静默失败；等待 guest 日志 `panel: shown` 后再交互。
  2. 截图预览含 12px 边距、坐标易偏；用像素分析量出控件位置并扣掉 pad；配置芯片隐藏「清除」后会右移，坐标要跟着状态变。
  3. guest 旧 exe 与主机新 release 可能同字节数不同哈希；验收前必须核对 SHA-256 并重新上传。
- 遗留：007b 联网搜索与引用待开；本片未接真实供应商 `include_usage` 验证（mock 覆盖 400 回退与缓存）；无独立内存测量。

## 2026-12-22 · 10 片复审（薄骨架 vs 重骨架）

- 用时：2026-12-22（同日，纯文档活，无代码改动）。
- 触发：`SLICES.md`「选片与架构规则」末条——累计 10 片（001–005、006a–006d、007a）后须复审是否转重骨架。
- 结果：**继续薄骨架，不转重骨架**，写入 `docs/decision-log.md` D031。
- 过程：
  - 该条引用的「轻骨架文档 §7」**不在仓库内**：`git log --all --name-only` 全历史无此文件，历史会话检索两次均 0 结果。改为按现存决策的「重审触发」重建判据（D001 延迟/内存、D002 前端复杂度、D003 worker 通道、D006 跨平台/协作/流水线、D016/D019/ISSUE-0001 面板内存），结论写入 D031 替代该缺失引用。
  - 逐条结论：跨平台无需求（Windows-only 定位 + AGENTS 硬规则）；多人协作/流水线无需求（单分支单 exe，10 片均 tag 收口，唯一缺口是无 CI，属补流水线而非换骨架）；前端未膨胀（15 文件、无路由/组件库/状态库）；无后台 worker（能力全在 Rust 原生层，ISSUE-0011/0013 仍 deferred）；面板打开内存仍不达标（7–8 进程 WS 323–484 MB / Private 94–238 MB vs ≤80 MB 预算）但空闲销毁后回落 11–12.5 / 1.7–2.0 MB、`webview2=0`，D019 结论无新证据推翻。
  - 新增观察：WebView2 冷启动 7.7–19 s、`STARTUP_TIMEOUT` 已放宽至 30 s（D030），是本架构最脆弱项。
  - 薄骨架失效信号逐项检查均未出现：无跨片返工失控、FILEMAP 10 片保持同步、149 tests + `CHECK OK` 从未失守、006c 整体替换 006a/006b 未留架构债。
- 同步修改：`docs/decision-log.md`（新增 D031）、`SLICES.md`（10 片复审条改为指向 D031 并列出重审触发）、`docs/issues/0001-panel-open-memory.md`（处理记录加 2026-12-22 一条，状态仍 `open`）。
- 遗留（写入 D031 代价）：无 CI；约 1790 行文档靠约定同步；ISSUE-0001 长期 open；冷启动 30 s 无加载进度反馈；7 项 deferred（0011/0012/0013/0017/0019/0020/0021）其中 0011/0013 落地会触碰 D003 协议假设。
- 007b 范围**本轮未定**：主机代理环境初步探测显示免费免 key 源仅 `cn.bing.com` 可用（200 / 111 KB / 10 个 `b_algo` 块），`so.com` 跳 `qcaptcha` 验证码、百度/搜狗 302、Mojeek 403、DuckDuckGo/Brave/Startpage/Yahoo/SearXNG 公共实例均不可达；且 cn.bing HTML 抓取踩 AGENTS「不搬浏览器档/反爬」边界。主机代理环境不等于 VM（D027），须在 guest 复测后再定 007b 通道范围与 SPEC。

## 2026-12-22 · 007b 前置：借鉴 dsh-union-search + VM 搜索源实测

- 用时：2026-12-22（同日；含 VM 网络修复）。
- 结论：**VM 实测推翻了主机探测的「只有 cn.bing 可用」结论**；007b 通道范围仍未定（等用户拍板），本轮只交实测数据与插件调研。
- 插件调研（`drscrewdriver/dsh-union-search`，MIT，源码已读 `src/engines/common.ts` / `free/bing.ts` / `free/so360.ts`）：
  - 架构是「HTTP SERP + 免 key API/MCP + 浏览器自动化（CDP 复用登录态）」混合；纯 HTTP 档约 60 个引擎，浏览器档另算。
  - **它能用的原因不是技术更先进，而是**：(1) 默认引擎就是 `bing`，用 `www.bing.com/search?q=..&mkt=zh-CN` + 固定 UA（Chrome/126）+ `Accept-Language`，正则抽 `<li class="b_algo">`——这套在主机与 guest 都逐字复现成功；(2) 带 `fetchHtmlWithRetry`（3 次 / 1.5 s / `len>500`）兜住 Bing 偶发 0 字节（约 1/5）；(3) 失败分类（quota/auth/bot-wall/transient/invalid-response）+ 有序回退 + 5 分钟 LRU 缓存；(4) 国产档（360/百度/搜狗）强制直连、外网档（ddg/yahoo/naver/seznam/wikipedia）默认走代理的出口表——**与本次 guest 实测完全一致**；(5) 相关性守卫（Bing 降级返回只匹配首 token 的无关页时抛 `low-relevance` 而非当空结果）。
  - 关键约束：Bing **不支持翻页**（插件 2026-12-05 四组实测 `count`/`first`/`FPIG`/RSS 全无效），超过 10 条只能给 10 条；360 真链在 `data-mdurl`、`a[href]` 是跳转壳。
  - 不适用的部分：浏览器档依赖 `dsh-browser-cdp` 复用已登录浏览器（带用户 cookie），与 FloatLite「常驻只有 Rust + Win32 原生」硬规则冲突；MCP 通道需要 Node 运行时。
- **VM 实测结果**（guest，经 VMnet1 → 主机 `vm-proxy.py`；完整表见 `TROUBLESHOOTING.md` 2026-12-22 段）：
  - 可用：`www.bing.com/search?mkt=zh-CN`（200 / 104 KB / **10 个 `b_algo`**，1378 ms，解析出 5 条正确标题+URL+摘要）、`search.seznam.cz`（200 / 229 KB）、`search.naver.com`（200 / 1.25 MB）、`api.github.com`（JSON 正常）、`api.stackexchange.com`（JSON 正常，`quota_max=300`）。
  - **主机不可达但 guest 可用**：seznam、naver、GitHub API、StackExchange API —— 证明主机探测结论不可替代 VM 实测。
  - 撞墙：`www.so.com` → `qcaptcha`（6468 B）、`www.baidu.com` → `bioc-static.cdn.bcebos.com/pages/ds_svcp.html`、`www.sogou.com` → `/captcha/?antip=web_sh2`。
  - 不可用：Mojeek 403、DuckDuckGo html/lite 超时、Yahoo / Wikipedia 502、Google News 超时、`api.mwmbl.org` 422。
- VM 网络修复（细节与教训见 `TROUBLESHOOTING.md`）：
  1. 主机 WLAN IP `192.168.196.103` → `10.169.146.124`；guest `192.168.196.220` / `10.169.167.73` 从主机均不通，但 guest 新增 `169.254.156.220`（VMnet1 段），`vmctl.ps1` 已指向它，`health` 正常。
  2. guest 代理改设 `169.254.156.119:8888`（主机 VMnet1 IP，不是 WLAN IP）；`vm-proxy.py` 白名单补 `169.254.156.220`（否则静默丢包，表现为全部超时、与源不可达无法区分）。
  3. VNC（`rfb.py` → `127.0.0.1:5901`）只能截屏；逐字符往 PowerShell 打字会被 PSReadLine 预测打散，`Win+R` 会被已开窗口吃掉。`vmrun` 报凭据错误。**当前唯一可靠执行通道是 `vmctl.ps1`（agent HTTP `8111`）**。
- 遗留 / 待用户决策：007b 通道范围（免费免 key SERP 为主 vs 用户自配 key provider 为主 + 免费回退）；Bing HTML 抓取与 AGENTS「不搬浏览器档/反爬」边界的取舍；seznam / naver 的解析规则未验证（本轮只确认 HTTP 200 与页面结构）；GitHub / StackExchange 等结构化 API 是否纳入通用搜索（它们是垂直源，不是通用网页搜索）。

## 2026-12-22 · 007b · 联网搜索与引用

- 用时：2026-12-22（同日；前半段由上一会话写到「前端构建通过、准备跑门禁」时中断，本会话接手）。
- 结果：完成，tag `slice-007b`；168 个单元测试通过（1 ignored），完整 `scripts/check.ps1` 退出 0 → `CHECK OK`。
- 接手时状态：代码已写完但未过门禁——`cargo fmt --check` 报 9 处格式差异，`cargo clippy -D warnings` 报 `http::request` 参数 8 > 7。修法：`cargo fmt`；`http::request` 加 `#[allow(clippy::too_many_arguments)]` 并写明理由（8 个参数各是一次请求的独立维度，合成结构体只会把字段换个地方写，还要再动 5 个调用点）。
- 本会话补的缺口（SPEC 验收 #4）：`frontend/src/lib/context.ts` 的 `searchTokens` 原本恒为 0，注入量没进 007a 明细。补法：`AiEvent::SearchStatus` 新增 `injection_tokens`（Rust 用 `context::estimate_text_tokens` 粗估注入块，`context.rs` 的该函数从 `#[cfg(test)]` 放开为运行时可用）；前端按会话匹配后传入 `computeContextStats`，有服务端 usage 时不重复计入总量、只在明细单列；发送 / 重生成 / 切会话 / 新建会话时清空旧值。
- 交付：
  - `src/ai/search.rs`（新增）：`SearchProvider` trait + `BingRssProvider` / `BingHtmlProvider`、`SearchError` 四分类、Transient 重试 3 次 / 1.5 s、长度守卫、相关性守卫、实体解码、注入块与失败块模板；15 项单测。
  - `src/ai/http.rs`：`RedirectPolicy::{Never, Follow}`（AI 请求恒 `Never`，搜索 `Follow` 以跟 Bing 的 302）。
  - `src/ai/engine.rs` / `protocol.rs` / `config.rs` / `mod.rs` / `context.rs`：`web_search` 开关、`WebSearchSet`、`search_status` 事件、worker 内先检索再注入、注入块只进当次请求。
  - `src/core/ipc.rs` / `src/panel_child.rs`：`open_url` 白名单（只放行 http/https）与 `ShellExecuteW` 打开。
  - 前端：`ChatView.vue` 联网开关、`Icon.vue` globe、`kit.css .web-btn`、`MarkdownBody.vue` 左键开浏览器 / Shift+点击复制、`store/ai.ts` 开关与检索状态、`lib/ai.ts` 事件类型。
  - 文档：`docs/FILEMAP.md`（search.rs、RedirectPolicy、open_url、症状表新增一行）、`SPEC.md` 实现结果与验收记录、本条 `LOG.md`、`SLICES.md`。
- 实测证据（2026-12-22，Windows 11 VM，release，guest 隔离目录 `C:\FLTest\007b\data`，mock `127.0.0.1:18772`，驱动脚本 `C:\FLTest\007b\drive_007b.py`）：
  - 开关：默认关时请求体无注入、无 search 日志（`007b-a-toggle-off.png`）；点击后 `config.json` 写入 `web_search:true`、日志 `search: 联网搜索开关已设为 true`（`007b-b-toggle-on.png`）；重启后按钮仍为开启态（`007b-c-restart-toggle-on.png`）。
  - 检索与注入：日志 `search: provider=bing-rss hits=5 ms=772 status=ok`；mock 抓包确认首条消息为 `system` 且含检索资料块（1120 字符）；历史文件 488 字节、不含注入标记与命中 URL。
  - 引用与明细：回答带 `[n]` 与来源清单（`007b-c-answer.png`）；上下文浮层「本次检索资料 ≈ 798」（`007b-c2-popover.png`）。
  - 链接：两个 http 链接各记一条 `panel: open url host=… ok=true` 并拉起 Edge；`mailto:` 弹「不支持的链接类型，未打开」且无 IPC（`007b-blocked-link.png`）；Shift+点击复制仍可用（`007b-toast-copy.png`）。
  - 隐私：guest 日志检索 `教程` / `检索资料` / `不可信数据` / `bing.com` / `摘要:` 均 0 命中。
  - 内存与残留：面板打开并检索一轮后 `floatlite` 18.1 MB + 22.6 MB（WS），WebView2 12 进程约 650 MB（本片未新增常驻进程）；经托盘菜单「退出」后 FloatLite 自身进程与 WebView2 均为 0（残留 6 个属系统 `SearchHost.exe`）。
- 教训 / 新坑：
  1. 上一会话在「跑门禁」前中断，门禁两道（fmt、clippy）都没过——收工前必须真的跑完 `check.ps1`，不能凭「编译通过、测试通过」推断。
  2. VM 里点击 WebView2 内的元素有两坑：浏览器被拉起后会盖住面板并抢焦点（要先 `taskkill msedge` 再点）；命中坐标必须按截图像素量（截图含 12px 边距），凭目测会差 10px 左右而静默点空——「点了没反应」先怀疑坐标，不要先怀疑功能。
  3. `javascript:` 链接根本不会变成链接：markdown-it 默认 `validateLink` 直接拒绝，渲染成纯文本。截图里看着像删除线其实是小字号 CJK 笔画，差点误判成「被拒样式」；用 `node` 跑一遍 `md.render` 才确认。渲染层 `is-blocked` 实际覆盖 `ftp:` / `mailto:` / 相对地址。
  4. `taskkill /IM floatlite.exe`（不带 `/F`）不会让壳退出——退出只走托盘菜单 `MENU_QUIT`。验证「退出无残留」的做法：向 `FloatLiteControl` 窗口发 `0x8001`（`lParam=0x0205`）弹出菜单，再对 `#32768` 菜单窗口发 3 次 `VK_DOWN` + `VK_RETURN` 选中「退出」。
- 遗留：检索失败 / HTML 回退未做 VM 实测（仅单测）；真实供应商的引用质量未验证；`docs/shots/007b-*.png` 为 mock 回放证据；ISSUE-0001（面板打开内存以 WebView2 为主）仍 open。

## 2026-12-23 · 007b 搜索返修（用户反馈「联网搜索只是摆设」）

- 起因：用户反馈联网搜索「没有正常使用」，截图「你能联网搜索吗」→「检索资料不足以回答。用到的来源：无」。主机日志与历史文件定位到三个问题：旧代码在解析前对整份响应体检查验证码墙，正常 RSS 摘要含 `captcha` 字样就误判 `BotWall`；用户问题整句被当检索词；「重试」被当普通关键词搜索。
- 改动：`src/ai/search.rs` 先解析、仅解析失败才判风控墙（`parse_bing_*_checked` + `classify_parse_failure`）；新增 `prepare_query`（去请求前缀、疑问尾词、丢弃搜索能力元问题子句）与 `is_retry_command`；`src/ai/engine.rs` 的 `start_send` / `regenerate` 统一改用 `search_query_for_messages`，重试命令复用上一条清洗后的检索词。
- 单测：search 新增 4 项（结果正文含 captcha 不误判、空挑战页仍 BotWall、问题句清洗、重试命令），engine 新增 1 项（清洗与重试复用）；总数 **173 passed / 1 ignored**。
- 实测（2026-12-23，主机 debug dev 模式，真实供应商）：
  - 「你能联网搜索吗」→ `search: provider=bing-rss hits=5 ms=508 status=ok`，回答「能……」并引 `[1] 联网工具 | DeepSeek API Docs`。
  - 「重试联网搜索」→ `ms=207 status=ok`（复用 `联网搜索`，不再搜「重试」）；模型说明上一轮没有具体检索主题并给出 [1]。
  - 「你去网上搜一下，GPT最近新出的电脑控制工具是什么」→ `ms=224 status=ok`；Bing zh-CN 只返回通用 ChatGPT / GPT 中文站，模型如实答「检索资料不足以回答」并列出 5 条来源；换成 `OpenAI Computer Use` / `Skydive OpenAI` 等英文关键词可命中相关结果。
- 门禁：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 通过；`cargo test --lib` 173 passed / 1 ignored；完整 `scripts/check.ps1` 退出 0 → `CHECK OK`（release 构建 29.12s）。
- 教训：搜索结果是外部内容，不能对整页做关键词风控判定——正文里出现验证码字样不等于页面是墙；失败分类必须晚于结构解析。自然语言问题句不能直接当 SERP 查询词；「重试」是控制命令，不是检索词。
- 遗留：Bing 对部分中文 GPT 问句返回通用页（不做翻译/改写）；检索失败 / HTML 回退仍未做 VM 失败注入；真实供应商引用质量仅做主机实测。

## 2026-12-23 · 008 对话视觉重做（五项体验改进第 1 项）

- 起因：用户 2026-12-23 反馈对话布局粗糙、用户与 AI 区分不明显（m00663 / m00711）；确认方案（m00738 / m00739）：AI 无气泡、背景跟随画布而非纯白；用户气泡右对齐、去「你」；正文约 15px / 1.7，标题、加粗、间距整体向豆包看齐；操作行悬停显示。五项体验改进占用 008–011，原 008 工具调用顺延为 012（详见 `SLICES.md` 编号说明）。
- 改动：`frontend/design/tokens.css`（`--surface-user: #D9EAE3`、`--fs-chat: 15px`、`--lh-chat: 1.7`、`--composer-h: 46px`、用户气泡圆角）；`frontend/design/kit.css`（用户气泡收紧 / 加对比、AI 透明、正文 15/1.7、strong 700、h1–h4 22/20/17/15、列表 / 代码块 / 表格重排、操作行弱化、输入区 15px；输入区 / 标题栏 / 状态栏水平留白 18px）；`ChatView.vue`（去掉「你」和每轮 AI 标头、时间移入操作行、操作行 hover/focus-within 显示且 `hover: none` 回退、对话区 padding 18px）；`App.vue`（Markdown 链接下划线弱化）。无 Rust / 历史数据 / 搜索改动。
- 门禁：完整 `scripts/check.ps1` 退出 0 → `CHECK OK`；**173 passed / 0 failed / 1 ignored**（无新增单测，本片仅模板 / CSS）；release 构建 28.19s；前端构建 dist 289.87 kB / gzip 99.49。
- 实测（2026-12-23，host；VM 未运行，仓库无 `vmctl.ps1`、主机未找到 `vmrun.exe`）：debug 内嵌当前 dist 连接真实供应商，发送两条 Markdown 样例（标题 / 加粗 / 列表 / 引用 / Python 代码块；对比表格 / 行内代码）。用户气泡右对齐无「你」；AI 无标头无白底，背景跟随画布；正文 15px，标题、加粗、列表、引用、代码块、表格渲染正常；悬停显示操作行（复制 / 重新生成 / 16:07），移开隐藏；`Shift+Tab` 聚焦「重新生成」时操作行因 `focus-within` 显示、focus ring 可见；420×600 内无横向溢出。证据：`docs/shots/008-chat-overview.png`、`008-chat-hover-actions.png`、`008-chat-table.png`、`008-chat-focus.png`。
- 内存（host release，`scripts/mem.ps1`）：面板打开 8 进程（6 个 `msedgewebview2`）WS 500.33 / Private 247.05 MB；`--panel-idle-seconds 2` 隔离实例空闲壳 1 进程 WS 12.71 / Private 1.96 MB，打开 8 进程 WS 496.07 / Private 244.16 MB，关闭 5s 后 1 进程 WS 14.38 / Private 2.13 MB、`webview2=0`。host 与 guest 版本不可直接比较（006c guest 基线面板 323.24 / 94.55 MB、空闲 11.15 / 1.68 MB）；面板仍由 WebView2 主导，ISSUE-0001 继续 open。
- 教训：1）正文放大到 15px 后必须同步输入框与留白，否则 composer 显小；操作行隐藏必须保留高度，并保留 `focus-within` 与 `hover: none`，否则键盘 / 触屏不可达。2）跨 host / guest 的 WebView2 内存不可直接对比，只看同一隔离条件下的面板打开 / 关闭回落。3）桌面截图 + Pillow 裁剪面板比在目标窗口上临时取区域更稳；遇到 `CONTROL_PREEMPTED` 先查 `ControlStatus`，不抢用户控制。
- 偏差 / 遗留：h3 采用 17px（SPEC 已同步）；标题栏 / 状态栏未改高度与图标，只统一水平留白与输入框字号；AI 标头删除后以「右气泡 vs 左正文」区分角色（截图确认）。后续 009 图片预览 / 复制 / 另存、010 划词工具条 / 结果卡、011 搜索智能化 + 行内来源、012（原 008）工具调用；本片未做 VM 视觉 / 内存实测。

## 2026-12-23 · 009 对话图片预览与复制/另存（五项体验改进第 2 项）

- 用时：未精确计时（2026-12-23 实现、门禁、VM 验收与文档收尾）
- 结果：完成，tag `slice-009`；新增 6 个单测（178 passed / 0 failed / 1 ignored），完整 `scripts/check.ps1` → `CHECK OK`；VM release 交互与内存证据齐全。范围取自用户 2026-12-23 五项体验改进第 2 项，不扩片。
- 改动：
  - Rust：`src/ai/protocol.rs`（`valid_attachment_id`）；`src/core/ipc.rs`（`PreviewSource` 与 `ImagePreview` / `CloseImagePreview` / `CopyPreviewImage` / `SavePreviewImage`，严格键与 source/index/attachment_id 校验）；`src/core/protocol.rs`（`ShellToChild::ImageData` / `ChildToShell::ImageRequest` 与图片 base64 校验）；`src/ai/engine.rs`（`pending_png` 只返回当前 attachment_id 的待发原图）；`src/imaging.rs`（`decode_png_bgra` 白底合成 RGBA→BGRA）；`src/panel_child.rs`（当前单张预览缓存、递增 token 的 `/image/<token>` no-store、历史/待发取原图、复制到 CF_DIB、另存 PNG、dev 模式 data URL 回退）；`src/panel_host.rs` / `src/app.rs` 转发与事件；`src/capture.rs` 仅复用。
  - 前端：新增 `frontend/src/components/ImagePreview.vue`（遮罩 z-index 8、0.25–8 倍缩放、滚轮以光标为中心、拖拽、双击复位、Esc capture 关闭、遮罩点击关闭、复制/另存/关闭工具栏、加载/失败状态）；`store/ai.ts`（预览状态、打开历史图/待发图、结果校验、复制/另存命令；待发 id 变化/清除与开历史/切会话/新建会话自动关闭；`validSrc` 接受 `http://floatlite.localhost/image/` 与 dev data URL）；`ChatView.vue` / `App.vue` / `Icon.vue` / `env.d.ts`。
  - 文档：`SPEC.md` 验收记录、`SLICES.md`、`AGENTS.md`、`README.md`、`docs/FILEMAP.md`、`TROUBLESHOOTING.md`、`docs/shots/009-*.jpg`。
- 门禁：完整 `scripts/check.ps1` 退出 0 → `CHECK OK`；178 passed / 0 failed / 1 ignored；fmt / clippy / `vue-tsc` + `vite build` / release（33.66s）通过；修复预览 URL 后完整复跑。
- 实测（VM release，2258×1360@96 DPI，`C:\FloatLiteTest\floatlite-009.exe`，种子会话 `009previewtest01` 900×600 PNG）：
  - 历史消息图与待发附件均打开 900×600 原图预览（`009-preview.jpg`、`009-pending-preview.jpg`）；按钮放大 125%、滚轮 149%、拖拽、双击复位 100%（`009-zoom.jpg`、`009-drag.jpg`）；Esc 关闭保留面板；点击遮罩关闭且未触发下方上传（`009-closed.jpg`）。
  - 复制：历史图与待发附件复制后 guest 剪贴板 `GetImage()` 均为 900×600；在画图 Ctrl+V 粘贴并显示 900×600（`009-paint-paste.jpg`）。
  - 另存为：历史图 `C:\FLTest\saved009.png` 4,709 B，SHA256 与源 PNG 一致（`B8DDB3BA82210F15D0A36D3963E0C68972592A36F30AB2633BD95AA26223BC3B`）；待发附件 `saved010.png` 64,169 B，回读 900×600、画面一致（待发链重新 PNG 编码，字节不同）；`009-save-dialog.jpg`、`009-saved-pending.jpg`。
  - 自动关闭：预览打开时用 UI Automation Invoke 遮挡下的「移除图片」→ 预览关闭、附件清除（日志 `CloseImagePreview` + `Ai(AttachmentClear)`，`009-auto-close.jpg`）；预览打开时打开历史 → 预览关闭。切会话/新建会话走同一 `closeImagePreview()` 路径（代码级；遮罩挡住会话行、活动会话时新建按钮禁用，未在 VM 单独触发）。
  - 进程与内存：面板打开 8 进程 / 6 个 `msedgewebview2`，WS 164.43 / Private 113.63 MB；关闭面板后默认 180 s 空闲销毁（`panel: destroying child pid=4680 (idle timeout)`、`panel: exiting`），随后 1 进程 / 0 个 WebView2，WS 1.86 / Private 4.41 MB。008 host 基线（打开 496.07 / 244.16 MB、关闭 14.38 / 2.13 MB）不可直接比较；同 guest 006c 面板 323.24 / 94.55 MB，本片 Private 高约 19 MB 未进一步归因。
- 教训 / 新坑（已写 TROUBLESHOOTING）：
  1. WebView2 中自定义协议实际基址是 `http://floatlite.localhost`，图片 URL 不能再写 `floatlite://localhost/`；单测覆盖不到 base URL，必须 VM 实测。
  2. 遮挡层下的按钮可经 UI Automation Invoke 触发，用于验证预览打开时的自动关闭路径；但物理点击会被遮罩拦截（也验证了点击不穿透）。
  3. 待发附件另存会经规范化 PNG 重新编码，字节与源 PNG 不一定相同，应以回读尺寸与画面一致为准；历史图片另存则字节一致。
- 遗留：下一片 010（划词工具条收起与结果卡固定/关闭）；本片 VM 仅 96 DPI，未做 150% 缩放实测；预览加载失败/过期响应只做代码与单测覆盖，未做故障注入；新会话路径自动关闭仅代码级验证；面板内存仍由 WebView2 主导（ISSUE-0001）。

## 2026-12-23 · 010 划词工具条收起与结果卡固定/关闭（五项体验改进第 3 项）

- 用时：未精确计时（2026-12-23 实现、门禁、VM 验收与文档收尾）
- 结果：完成，tag `slice-010`；新增 7 个单测（185 passed / 0 failed / 1 ignored），完整 `scripts/check.ps1` → `CHECK OK`；VM release 交互、隐私日志与内存证据齐全。范围取自 `SLICES.md` 010 行，不扩片。
- 改动：
  - `src/selection/mod.rs`：`ActiveSelection` 新增 `pinned` / `toolbar_hidden` 与 `has_card` / `toggle_pin` / `outside_click` / `selection_lost`；`SelectionWorkerEvent::SelectionCheck { seq, present }`；80ms UI tick 比较前台窗口（本进程划词 UI 窗口获焦不判定，其他窗口含面板算切窗）；同一目标窗口前台每 400ms 在短命线程核对一次选区文本；有卡（非 Normal/TooLong）时选区消失只隐藏工具条保留卡，无卡则结束；未固定外部按下 dismiss 整组，固定后外部按下只隐藏工具条且不停止朗读/生成；Close/Esc 始终 dismiss；新 `begin_selection` 清 `pinned`/`toolbar_hidden` 替换旧卡；旧 seq 结果丢弃时复位 `verify_inflight`。
  - `src/selection/capture.rs`：`spawn_selection_check` 短命线程（`GetFocusedElement` → 父链 `TextPattern.GetSelection()`，`selection_text_matches` trim 并规整 CRLF；UIA 不可用/无 focus 返回 `None` 不误收）；不读剪贴板、不写选区文本到日志。
  - `src/ui/selection.rs`：所有卡型头部 Close 左侧新增 Pin（`HeaderIcon::Pin` / `SelectionResultClick::TogglePin`；固定态 ACCENT 高亮；`CardView.pinned` 不进入 `card_identity`，切换不重置滚动/hover）；`hide_toolbar`、`owns_window`。
  - 文档：`SPEC.md` 验收记录、`SLICES.md`、`README.md`、`AGENTS.md`、`docs/FILEMAP.md`、`TROUBLESHOOTING.md`、新增 `docs/shots/010-*.jpg`。
- 门禁：TDD 先落 7 项失败单测（`cargo test --no-run` 30 个编译错误）再实现；`cargo test` 185 passed / 0 failed / 1 ignored；`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、完整 `scripts/check.ps1` 退出 0 → `CHECK OK`（前端未改）。
- 实测（VM release，2258×1360@96 DPI，记事本 `010.txt`，guest 隔离数据目录）：
  - 划词工具条出现后 Delete/Ctrl+X、右箭头折叠选区、Alt+Tab 切窗：工具条自动收起，已有结果卡保留（`010-selection-lost.jpg`、`010-delete-keeps-card.jpg`、`010-window-switch.jpg`）。
  - 未固定外部左键/右键：工具条与卡整组关闭（`010-unpinned-outside.jpg`、`010-rightclick-outside.jpg`）；固定后外部左键：只收工具条、卡保留（`010-pinned-outside.jpg`）；Pin 高亮为强调色（`010-pinned.jpg`）；固定卡 Close/Esc 关闭整组。Esc 关闭整组在加载卡上验证。
  - 新划词替换旧卡（旧工具条/旧卡消失，只出现新工具条和新卡）；有卡时点工具条「复制」→ 工具条与卡都保留、按钮 hover 可见（`010-toolbar-click.jpg`）；点卡内 Pin/Close 不误收。工具条与加载/失败卡：`010-toolbar.jpg`、`010-loading.jpg`。
  - 隐私：guest 日志检索 `quick brown` / `toolbar hides promptly` / `additional words` 均 0 命中；日志只记 captured chars、ai translate started/timing/failed 等长度/耗时。
  - 内存（`scripts/mem.ps1`，重启 fresh 实例，避免多次划词后 allocator 保留干扰）：空闲 1 进程 / 0 WebView2 WS 11.82 / Private 1.98 MB；工具条 20.91 / 4.03 MB；结果卡 28.02 / 8.46 MB。同 guest 006c 基线 11.15/1.68、19.78/3.19、25.80/4.16 MB；工具条 +0.84、卡 +4.3 MB Private，WS 仍低，记观察项（未归因到 400ms UIA 核对线程 COM/allocator 保留或请求缓冲）。
- 教训 / 新坑（已写 `TROUBLESHOOTING.md`）：
  1. 过期 `SelectionCheck` 结果被丢弃时若不复位 `verify_inflight`，400ms 核对永久卡住，之后同窗口内删除/折叠选区不再自动收起工具条。
  2. 前台窗口判断要排除本进程划词 UI 窗口，否则点卡内按钮会误收工具条；UIA 读取失败按未知处理不收起；选区文本比较必须 trim + 规整 CRLF。
  3. guest 断网时真实模型请求超时进入加载/失败卡，可验收卡片状态，但流式生成中固定仅由单测覆盖；不要把超时卡写成已实测流式。
- 遗留：VM 仅实测记事本，未测 Edge；固定态在生成中流式期间保留由单测覆盖；Alt+Tab 后记事本仍显示，只验证工具条隐藏与卡保留；结果卡高度随加载/失败状态变化；Private 增量未进一步归因。下一片 011（搜索智能化、检索状态行与行内来源）。

## 2026-12-23 · 011 搜索智能化、检索状态行与行内来源（五项体验改进第 4 项）

- 用时：未精确计时（2026-12-23 实现、门禁、VM mock 验收与文档收尾）
- 结果：完成，tag `slice-011`；新增 10 个单测（195 passed / 0 failed / 1 ignored），完整 `scripts/check.ps1` → `CHECK OK`；VM release 交互、隐私日志、会话 JSON 与内存证据齐全。范围取自 `SLICES.md` 011 行，不扩片。
- 改动：
  - `src/ai/search.rs`：新增查询规划响应解析（JSON 数组 / 编号 / 引号 / 空行，去重、每题截断 80 字、最多 3 条 `MAX_PLAN_QUERIES` / `MAX_PLAN_QUERY_CHARS`）；多查询结果合并、URL 规范化去重（小写 scheme/host、去 `www.`、fragment、末尾 `/`、`utm_*`/`fbclid`/`gclid`）、按 query token 在标题/摘要中的命中打分（标题 +3、摘要 +1，token 去重）稳定排序取前 5；低相关换词重试辅助；注入提示词只要求正文 `[n]`、删去末尾统一来源清单，保留资料不可信声明与「资料不足直说」；失败块说明未检索到资料并提示可重试。
  - `src/ai/history.rs`：`Source` 模型（`title/url/snippet` 严格键与长度，URL 仅 http/https）；`Message.sources` 仅 assistant 可选、≤5、为空时不写键，user 带 `sources` 拒绝；旧会话无该键兼容读取。
  - `src/ai/engine.rs`：`SearchPhase`；worker 内在原有 `ai-chat` 线程同步执行规划（同 `chat_url`/模型/密钥，`stream:false`、`max_tokens:120`、`temperature:0`、最近 4 条消息截断 300 字、提示每行 ≤40 字），1–3 路 `search::search` 串行检索；首轮空结果原因为 `LowRelevance`/`InvalidResponse` 时再规划一次换词（失败用本地换词，最多一次）；`SearchStatus` 在开始/合并成功/失败时发 `searching`/`done`/`failed`，成功时主线程把 `sources` 挂到当前 assistant 消息并随完成保存；规划失败、超时、HTTP 错误与空结果一律回退 `prepare_query` 单查询；不新增线程/进程/provider。
  - `src/ai/protocol.rs`：`AiEvent::SearchStatus` 改为 `session_id` + `phase` + `provider` + `hits` + `elapsed_ms` + `injection_tokens` + `sources`；编码/解码严格校验（`done` 要求 `hits>0`、`hits==sources.len()`、`injection_tokens>0`；`failed` 要求 `hits==0`、sources 空、`injection_tokens>0`；`searching` 要求 `hits==0`、sources 空）；Debug/日志只打阶段、provider、数字，不打标题/摘要/URL/查询。
  - 前端：`lib/ai.ts` / `store/ai.ts` 新事件与 `sources` 类型，切换会话/发新消息/重新生成清空实时状态，历史重开由最新 assistant 非空 `sources` 推导「已完成搜索，找到 N 篇资料」；`MarkdownBody.vue` + `lib/markdown.ts` 把正文普通文本中的 `[n]`（有效编号且不在代码/链接内）渲染为截断 14 字的网站标题 `.md-cite` chip，原生 `title` 为「标题\n摘要\nURL」，左键/Enter 走既有 `open_url`，Shift+点击复制 URL，可键盘聚焦，无效编号保持纯文本；`ChatView.vue` 顶部状态行（正在搜索… / 已完成搜索，找到 N 篇资料 / 检索失败，已按已有知识回答）并向 MarkdownBody 传 `sources`；`App.vue` 样式。
  - 文档：`SPEC.md` 验收记录、`SLICES.md`、`README.md`、`AGENTS.md`、`docs/FILEMAP.md`、`TROUBLESHOOTING.md`、新增 `docs/decision-log.md` D033、`docs/shots/011-*.jpg`。
- 门禁：TDD 先落失败单测（`cargo test` 17 个编译错误）再实现；最终 `cargo test` 195 passed / 0 failed / 1 ignored；`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`pnpm --dir frontend build`、完整 `scripts/check.ps1` 退出 0 → `CHECK OK`。
- 实测（VM release，2258×1360@96 DPI，隔离数据目录，mock AI/规划 + mock Bing RSS/HTML，hosts + 本地自签证书）：
  - 成功：中文问题发送后顶部先「正在搜索…」（`011-01-searching.jpg`），随后「已完成搜索，找到 3 篇资料」（`011-02-answer.jpg`），正文 3 个行内标题 chip，末尾无统一来源清单；日志 `search: plan ok retry=false queries=2`、两次 `bing-rss hits=2 ms=1235/1217`。
  - 行内来源：悬停 chip 显示原生 tooltip：标题「Rust 内存占用优化」+ 摘要「Rust 内存占用优化指南，含 WebView2 场景」+ URL `https://example.com/rust-memory-guide`（`011-04-chip-hover.jpg`）；点击 chip 打开 Edge example.com，日志 `ipc: OpenUrl` / `panel: open url host=example.com ok=true`（`011-05-chip-open.jpg`）；Shift+点击复制 URL 到剪贴板且无新 `OpenUrl`（`011-06-copy-url.jpg`，用 guest 端 P/Invoke 模拟 Shift+mouse）。
  - 历史重开：成功会话重开仍显示状态行与 3 个 chip（`011-08-history-reopen.jpg`）；会话 JSON assistant 含严格 `sources:[{title,url,snippet}]×3`，无检索词；日志 search 行只含规划成功/失败、查询个数、provider、条数、耗时、状态，无问题/检索词/标题/摘要/URL。
  - 低相关重试：mock 首轮返回低相关/解析失败 → `search: plan ok retry=true queries=2` 换词命中 → 「已完成搜索，找到 2 篇资料」（`011-10-retry-done.jpg`）；mock 日志确认只发生首轮规划与一次重试规划。
  - 失败：mock 503，约 28 s 后顶部「检索失败，已按已有知识回答」，正文仍生成「本次未检索到可用资料，我按已有知识回答：…」（`011-11-search-failed.jpg`），日志 WARN 检索失败、无查询/URL。
  - 关闭联网 / 新会话：关闭联网后发送，无状态行，mock 收到 plain 请求（`011-12-search-off.jpg`）。
  - 退出与内存：面板打开（历史含图 + 待发附件 + 联网成功会话）8 进程 / 6 个 `msedgewebview2`，WS 372.12 / Private 108.74 MB；关闭面板默认 180 s 空闲销毁（`panel: destroying child pid=11216 (idle timeout)` / `panel: exiting`）后 1 进程，WS 18.99 / Private 3.59 MB，`webview2=0`；再从悬浮球右键菜单「退出 FloatLite」正常退出，日志 `shell: shutdown complete` / `shell: exiting`，无 `floatlite-011` 残留（剩余 WebView2 为系统 SearchHost）。同 guest 009 面板 164.43 / 113.63 MB、关闭后 1.86 / 4.41 MB；Private 基本持平（+约 5 MB 内，未精确归因），WS 随 WebView2 进程调度波动；未新增常驻线程/进程。008 host 基线不可直接比。
- 教训 / 新坑（已写 `TROUBLESHOOTING.md`）：
  1. VM 里 WinHTTP AUTO_PROXY / WinINet 代理会截走 mock 域名，验收前须临时清两项代理并收尾恢复原值。
  2. mock Bing RSS 正文须 ≥ `MIN_BODY_BYTES=500`，否则被当空响应进入重试并最终失败；mock 需加 filler。
  3. mock 503 的失败路径约 28 s（2 查询 × 2 provider × 3 次 × 1.5 s 退避），不要在 5–10 s 判定卡死。
  4. Shift+点击在 VM 自动化里不生效，需 guest 端同脚本 `keybd_event`+`mouse_event`。
  5. 含 `sources` 的新会话不能被旧二进制读取（未知键拒绝），不要拿旧 release 直接读新数据目录。
  6. `mcp__windows_vm__Screenshot` 偶有延迟/错位，证据统一用 `vmctl.ps1 shot -Local`。
- 遗留：真实 Bing 命中质量未在 VM 验证（网络经代理，验收用 mock 覆盖规划/合并/重试/失败/UI/日志/JSON）；「A」原文缺失，暂按 assistant 可选 `sources` 实现（D033，待用户确认）；规划提示词 ≤40 字 / 解析器截断 80 字；失败或无来源历史重开无状态行按不做项；面板内存仍由 WebView2 主导（ISSUE-0001）。下一片 012 工具调用最小集。

## 2026-12-24 · 012 联网搜索质量与检索词/状态行修复

- 用时：约 1 小时（2026-12-24 实现、门禁、真实网络与 VM 验收、文档收尾）
- 结果：完成，tag `slice-012`；204 passed / 0 failed / 2 ignored（search 模块 35 项）；完整 `scripts/check.ps1` 退出码 0 → `CHECK OK`。关闭 ISSUE-0025/0027/0028；下一片 013（工具调用最小集）。
- 改动：
  - `src/ai/search.rs`：新增 Keenable 公开池（`POST https://api.keenable.ai/v1/search/public`，`x-keenable-title: floatlite`）、Firecrawl v2 `/search`、Exa MCP `tools/call: web_search_exa`（SSE/JSON）、Tavily `/search` + `x-tavily-access-mode: keyless` 四个纯 Rust 适配器与解析器；`SearchProvider::search` 接收取消标志与 deadline；`search_within`/`run_providers` 固定顺序 `keenable→firecrawl→exa→tavily→bing-rss→bing-html`，第一份通过守卫的结果即停；`SEARCH_BUDGET=30s`、`API_TIMEOUT_MS=8000`、`API_BODY_LIMIT_BYTES=512KB`、`MAX_PROVIDER_CHARS=40`；`api_status_error_kind`（429/5xx Transient、401..=403 BotWall）；`is_low_relevance_for`（新通道全部 token 零命中才低相关，中文 bigram；Bing 保留旧规则）；`SearchOutcome.provider` 改 `String` + `append_provider_ids` 去重保序 ≤40；`build_injection_block` 双层口径；`strip_task_words` + `TASK_PREFIXES/TASK_SUFFIXES` 在 `prepare_query` 末尾与 `parse_plan_response` 候选上统一应用，清理为空的候选丢弃；新增解析/错误分类/回退/预算/清洗/注入块单测（模块共 35 项）与 `#[ignore]` 手测 `live_search_probe_manual`。
  - `src/ai/engine.rs`：`plan_search_queries` 提示词声明任务词/输出要求不是检索词；Ok 分支传 `&outcome.provider`。
  - `frontend/src/components/ChatView.vue`：删除顶部全局 `searchLine`；`MessageRow` 增加 `searchLine`，`rows` 计算属性按「当前会话实时 `searchStatus` + 最后一条 assistant」推导实时状态，其余消息按自身非空 `sources` 显示历史完成状态；状态行渲染在 `.msg-ai` 顶部（`MarkdownBody` 前），`margin: 0 0 8px`。`store/ai.ts` 与 `SearchStatus` 协议未改。
  - 文档：`SPEC.md` 验收记录、`SLICES.md`、`README.md`、`AGENTS.md`、`docs/FILEMAP.md`、`docs/decision-log.md`（D035，并修正顶部最大编号为 D035）、`docs/issues` 删除 0025/0027/0028 并更新索引、`docs/shots/012-*.png`、`TROUBLESHOOTING.md`。
- 门禁：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（204 passed / 2 ignored）、前端 `vue-tsc` + `vite build`、`cargo build --release` 均通过；完整 `scripts/check.ps1` 退出码 0 → `CHECK OK`（宿主机 2026-12-24）。
- 真实网络改后固定查询集（宿主机 2026-12-24，`#[ignore]` 手测，真实网络，Keenable 首选全部成功，各 5 条且相关）：`2026 年 AI 最新进展` 719 ms；`DeepSeek R1 发布时间` 475 ms；`Rust 和 C++ 内存安全对比` 546 ms；`本福特定律是什么` → `本福特定律` 505 ms；`简要说一下最近的大模型排名` → `最近的大模型排名` 597 ms；`Python GIL 是什么` → `Python GIL` 557 ms。改前基线（Bing RSS 直连旧清洗）：AI 新闻返回节假日通知、Rust/C++ 只回泛 Rust 教程、大模型排名回「简要」词典释义、Python GIL 回 python.org 首页。
- 通道可用性：改前宿主 curl：Keenable MCP 可达、Firecrawl 200、Exa MCP 200、Tavily keyless 先 429 重试后 200、anysearch TLS 失败、DDG 超时、Bing HTML 302；应用 VM 实测三路查询均 `provider=keenable hits=5 status=ok`。
- VM release 真实网络（2026-12-24，Windows 11 VM，2258×1360@96 DPI，`C:\FloatLiteTest\floatlite.exe`，默认数据目录与真实模型配置，联网默认关→点击开）：输入「请简要介绍一下 2026 年 AI 最新进展」并发送；日志 `ipc Ai(WebSearchSet { enabled: true })`、`search: plan ok retry=false queries=3`、三次 `search: provider=keenable hits=5 ms=645/575/545 status=ok`、`ai usage prompt_tokens=1391`。界面：顶部除「FloatLite•就绪」无全局搜索行；用户气泡下、AI 回答上方显示状态行「已完成搜索，找到 5 篇资料」（绿点）；回答引用 hai.stanford.edu、新华社等来源并带行内 `[n]` chip；回答可滚动看到正文。关闭面板再开，历史仍显示该状态行（日志 `panel: closed → hidden → suspended (generation 2)`，重开 `prepare/shown` 172 ms）。证据 `docs/shots/012-00-launch.png`、`012-01-panel.png`、`012-02-search-status.png`、`012-03-history-status.png`。
- 内存（VM，关闭面板 5 s 后 `scripts/mem.ps1`）：`processes=8 webview2=6 working_set_total=98.32 MB private_total=103.38 MB`（壳 PID 8224 8.05/4.42 MB，挂起面板子进程 PID 4772 0.82/3.94 MB）。未新增常驻进程/线程；挂起态仍保留子进程与 WebView2，空闲 180 s 销毁沿用既有机制。
- 教训 / 新坑（已写 `TROUBLESHOOTING.md`）：
  1. 匿名免 key 端点会 429/限流与变更；必须保留 Bing 兜底与总预算，失败不阻断回答。
  2. 中文相关性守卫如果按单词切分容易误杀，改为 token 零命中（中文 bigram）判低相关，并用真实中文查询集校准。
  3. 任务词清洗必须在规划提示词和本地解析两端都做，否则模型仍可能输出「简要」；纯任务词清洗为空时直接丢弃候选。
  4. VM 证据截图统一用 `vmctl.ps1 shot -Local`；`mcp Screenshot` 偶有延迟/缩放。点击悬浮球坐标按实际 VM 布局为 [2200,1255]（旧 [2218,1288] 在球外）。
  5. `edit`/`apply_patch` 偶发 `ReplaceFileW` EIO（Win32 1175），重试即可；`br#` 不接受非 ASCII，中文测试夹具用 `r#"…"` + `.as_bytes()`。
- 遗留：实时 `searching`/`failed` 状态行与切会话/缩放未在 012 的 VM 实测中单独取图（沿用 011 mock 验收的同一状态机，类型检查覆盖）；退出后残留未在本片重新单独执行验收（无新增进程/线程，011 已验证）；面板内存仍由 WebView2 主导（ISSUE-0001）；匿名通道稳定性与条款风险记入 D035 重审触发。下一片 013 工具调用最小集。

## 2026-12-24 · 文档入口重构（非切片）

- 起因：用户提出开工阅读过重，担心 AI 每次干活先读大量无关文档。
- 改动：`SLICES.md` 拆为 `SLICES/001.md` … `SLICES/013.md` + `SLICES/README.md` 索引（每片独立档案，索引只留状态与一句话）；原 `SPEC.md` 并入 `SLICES/012.md` 后删除；根目录新增 `CURRENT.md`，只记录当前任务/状态/下一任务与入口；`AGENTS.md`、`README.md`、`docs/FILEMAP.md`、`docs/issues/README.md` 同步指向新入口；`src/ai/search.rs` 顶部注释的 `SPEC.md` 引用改为 `SLICES/012.md`。
- 规则：开工只读 `CURRENT.md` 与其指向的文件；`LOG.md` / `TROUBLESHOOTING.md` / `docs/decision-log.md` 只按关键字查，不整读；收工同步 `CURRENT.md`、`SLICES/<编号>.md`、`SLICES/README.md`、`LOG.md`。
- 验证：本次不改行为，仅文档与一处注释；未重跑完整门禁（合并后已跑 `scripts/check.ps1 -SkipInstall -Fast` → `FAST OK`，204 passed / 2 ignored）。

## 2026-12-24 · 012b 对话排版与界面清理（ISSUE-0026 / 0029）

- 用时：约 1 小时（实现、完整门禁、VM release 真实模型与交互验收、文档收尾）
- 结果：完成交付，tag `slice-012b`；205 passed / 0 failed / 2 ignored；完整 `scripts/check.ps1 -SkipInstall` 退出码 0 → `CHECK OK`（release 构建 9m12s；Fast 亦为 `FAST OK`）。关闭 ISSUE-0026 / 0029，保留 ISSUE-0030（Skydive 搜索）open；下一片候选 013（工具调用最小集）。`CURRENT.md` 仍为进行中，待人工验收后由用户改为已完成。
- 改动：
  - `src/ai/engine.rs`：新增 `ANSWER_STYLE_PROMPT`；`build_chat_body` 始终先插入唯一一条 system 消息（通用回答格式与可选检索注入合并）；只进请求不写历史。要求结论先行、2–5 条加粗短标签 bullet、短问题克制分点、重点加粗、结尾一句通俗总结、资料不足不编造，保留 `[n]`/来源 chip 约束。
  - `frontend/src/App.vue`：删除对话顶部 `.brand` 与整个 `.statusbar`（状态文案、上下文 pill/弹层、快捷键提示）及关联状态/函数/监听；保留右上按钮与标题栏拖拽。
  - `frontend/src/components/ChatView.vue`：在输入框底栏发送/停止按钮左边显示 `≈ N tokens`（有消息时；空会话隐藏），沿用 `computeContextStats`/`formatTokenCount`；只显示 token 数，单行截断。
  - `frontend/src/store/ai.ts`：删除 `contextPopoverOpen` 与 toggle/close 函数及相关重置。
  - 文档：`SLICES/012b.md` 验收记录、`SLICES/README.md` 索引、`docs/issues` 删除 0026 / 0029、`LOG.md`、`TROUBLESHOOTING.md`、截图 `docs/shots/012b-*.png`；`docs/FILEMAP.md` 未改（无文件增删/职责变化）。`CURRENT.md` 保持“进行中”（等待人工验收）。
- 验收证据：
  - 单测：205 passed / 2 ignored；新增/调整 `build_chat_body` 测试（system 置首、回答格式提示与检索注入合并为一条、可见消息顺序数量、无 system 写历史、图片索引不回归）。
  - VM release 真实模型 5 类样例（默认联网开）：Q1 事实 `量子计算中，量子比特和经典比特最核心的区别是什么？`、Q2 对比 `IPv4 和 IPv6 的主要区别是什么？列 3 个要点。`、Q3 步骤 `如何在 Windows 11 中关闭通知？分步骤说明。`、Q4 概念 `用通俗的话解释一下什么是熵？`、Q5 资料不足 `请告诉我 FloatLite 2026 年 11 月的全球下载量。`；均首句结论/首句直接说明无数据，事实/对比/步骤/概念均有 2–5 条加粗短标签 bullet 与通俗总结，带 `[n]` 来源；Q5 明确无法给出数字、要求补充来源且不编造。历史 `1a2a6c666ea2c140.json`、`1a2a6c7744a2c141.json`、`1a2a6c84db52c142.json`、`1a2a6c8e6d42c143.json`、`1a2a6c9700e2c144.json`；截图 `docs/shots/012b-fact.png`、`012b-compare.png`、`012b-steps.png`、`012b-concept.png`、`012b-insufficient.png`。
  - 界面交互（VM release）：空会话无 `.brand`/statusbar、底栏仅 +/联网且无 token（`012b-empty.png`）；发送后 composer 底栏显示 `≈2.6K tokens`（`012b-composer-token.png`）；历史重开后 token 仍显示（`≈1.7K tokens`）；配置页可进可返；停止按钮与 Esc 均中断流式并出现“重新生成”；空闲 180s 后 `--panel` 子进程与 WebView2 全部退出；加号菜单、联网开关、全球热键 `Ctrl+Shift+Space`、图片附件与看图描述正常；悬浮球右键退出后无 `floatlite.exe` / FloatLiteTest 相关 `msedgewebview2.exe` 残留（面板开着退出亦无残留）。
  - 内存（Win32_Process WorkingSet）：面板打开时主进程 10.0 MB + `--panel` 7.7 MB + 6 个 FloatLite WebView2 94.4 MB = 112.1 MB（不含系统 SearchHost 自己的 WebView2）；空闲 180s 后面板销毁仅主进程 3.2 MB；退出后无残留。
- 教训 / 新坑（已写 `TROUBLESHOOTING.md`）：
  1. `mcp__windows_vm__Type` 对 WebView 输入框仍报 “The typed text did not arrive: field reads back ''”，改用 guest `Set-Clipboard` + 点击输入框 + `Ctrl+V` + 点击发送。
  2. 本片 `vmctl.ps1 shot` 两次卡住/超时约 120s 并拖累 Windows-MCP connect timeout；改用 MCP Screenshot 返回的 host 附件复制到 `docs/shots/`。
  3. `vmctl.ps1 put`/`get` 要用 `-Remote` / `-Local` 指定对端（`put <host local> -Remote <guest>`；`get <guest> -Local <host>`）。
- 遗留：前端 token 估算未计入新增 system 提示，短时略低估实际请求 token；删除底栏后上下文 70%/90% 提醒与明细入口一并消失（0029 已接受），`contextLimit` 行为与 `context.ts` 估算不变，后续若需提醒另开 issue；配置页仍保留上下文上限选项与旧文案（`contextLimit` 面板，本轮不改）；ISSUE-0030 open。下一片 013（工具调用最小集）。
- 人工验收（2026-12-24）：用户确认 012b 验收通过；`CURRENT.md` 改为“已完成”，`SLICES/012b.md` 与 `SLICES/README.md` 索引同步；下一片候选 013（待开），ISSUE-0030 待定切片。

## 2026-12-24 · 013a 工具调用循环与联网搜索工具化（web_search）（ISSUE-0030）

- 用时：约 4 小时（实现、真实探测与两轮回归、完整门禁、VM release 验收、文档收尾）
- 结果：完成交付，tag `slice-013a`；228 passed / 0 failed / 5 ignored；完整 `scripts/check.ps1` 退出码 0 → `CHECK OK`（frontend build、fmt、clippy、release 均通过）。`CURRENT.md` 仍为进行中，待人工验收后由用户改为已完成。
- 改动：
  - 新增 `src/ai/tools.rs`：`web_search` 工具定义与参数校验（queries 1–3、freshness、lang）、流式 `tool_calls` 分片合并（按 index）、每回答预算（快档 1 次 + 深档最多 2 次，硬上限 4 次）、400/422 视为工具协议被拒、引用过滤器（只放行 `1..=max` 的 `[n]`，保留 Markdown 链接，不自动补引用）。
  - `src/ai/engine.rs`：工具循环（模型自决调用 `web_search`，工具结果回填当次请求）、无独立规划模型；原始问句/上下文查询形成；快慢两档与证据充分性判断；联网关闭不提供工具；明确要求搜索但首轮未调用时确定性兜底一次；400/422/参数或名称无效时回退固定管线；停止/关闭取消；`DeltaReset` 清理流式前文；系统提示含日期/引用规则/证据边界；日志只记阶段/通道/命中数/耗时/结束原因。
  - `src/ai/search.rs`：`SearchFreshness` 时效检测与各通道时间过滤；三槽并发（keenable/tavily、firecrawl/exa、bing-rss/bing-html）与槽内补位；`build_query_plan`（原始问句+模型查询+关键词变体、短追问按上下文还原）；证据充分性（实体共现+时效）；排序综合多渠道共识、官方来源、标题/摘要实体匹配、日期与中文 bigram；内存 LRU 缓存（300 s / 32 条）；每轮候选 10、证据/来源最多 8；注入块含站点/日期/来源通道。
  - `src/ai/protocol.rs`、`frontend/src/lib/ai.ts`、`frontend/src/store/ai.ts`：新增 `delta_reset` 事件（清空当前 assistant 流式内容）；检索来源上限 5→8。`src/ai/history.rs`：`MAX_SOURCES` 5→8，旧 ≤5 历史兼容。
  - 文档：`docs/FILEMAP.md`（tools.rs 条目、职责与症状表）、`SLICES/013a.md` 验收记录、`SLICES/README.md` 索引、`TROUBLESHOOTING.md`、截图 `docs/shots/013a-vm-turn1.png` / `013a-vm-turn2.png`；`CURRENT.md` 保持“进行中”。
- 验收证据：
  - 单测：新增工具/引用/循环/查询形成/缓存/排序/时效/回退/取消等用例（详见 `SLICES/013a.md` 验收记录）；`cargo test --lib` 228 passed / 5 ignored。
  - 真实网络固定回归 `live_skydive_regression_manual`：7 例全部 `SUFFICIENT=true ENTITY=true OFFICIAL=true HITS=8`，耗时 2.1–12.1 s；`live_skydive_two_turn_manual`：TURN1 `sources=8 citations=12 valid=12 ms=24494`，TURN2 `sources=8 citations=13 valid=13 ms=26497`，两轮均答出 OpenAI Skydive，未答成跳伞。
  - VM release（真实端点）：首轮日志 `search: worker status=done rounds=2 calls=1 hits=8 searched=true ms=13874`，回答带 `[1][4]` 引用与 8 条来源、状态行「已完成搜索，找到 8 篇资料」；次轮「skydive呢」日志 `search: worker status=done rounds=2 calls=1 hits=8 searched=true ms=27666`，回答首句定位 OpenAI Skydive 并含 `[1]`–`[8]` 引用。日志未见 query/URL/正文。
  - 内存（VM 面板打开且两轮完成后）：floatlite 主壳 7.1 MB + `--panel` 3.3 MB + 6 个 FloatLite 相关 `msedgewebview2` 进程；Esc 后面板 hidden → suspended；空闲 180 s 后 webview 与 `--panel` 全部退出，仅剩主壳 3.1 MB。截图 `docs/shots/013a-vm-turn1.png`、`013a-vm-turn2.png`。
- 教训 / 新坑：
  1. 匿名通道瞬时波动（Firecrawl `Transient reason=http status`、Exa 一次 0 items）在三槽并发补位下不阻断整轮；日志只留通道/状态/条数，便于排障又不泄露查询。
  2. 单 token 命中不能放行新通道结果：`skydive` 裸词会命中的跳伞页，必须要求英文实体共现（或混合问句命中词数门槛），否则会重演 ISSUE-0030。
  3. 短追问规划不能让模型给的精确查询被上下文拼接覆盖；`build_query_plan` 仅首路用上下文还原，模型补充查询原样保留。
  4. 真实模型在工具轮会先返回 `reasoning_content` 且 content 为空；必须忽略 reasoning 并等待 `finish_reason=tool_calls`，`DeltaReset` 仅在确实先输出正文时发。
  5. 本片 VM 上 `mcp Type` 对 WebView 输入框可正常读回，与 012b 记录相反：使用时以读回结果为准，失败再用剪贴板粘贴。
- 遗留：真实 VM 只跑 Skydive 两轮；「无需搜索」「模型不支持工具回退」由 mock 单测覆盖；ISSUE-0030 待人工验收后关闭（当前仍 open）；013b（read_page + 深度补搜 + 完整评测）与 014（本地只读工具与工具卡片）未开。
- 人工验收（2026-12-25）：用户确认真人测试已完成，013a 验收通过；`CURRENT.md` 改为“已完成”，`SLICES/013a.md` 与 `SLICES/README.md` 索引同步，按约定删除 `docs/issues/0030-search-skydive-miss.md`。下一片按 D036 为 013b（待开）。

## 2026-12-25 · CI 门禁（GitHub Actions）

- 结果：新增 `.github/workflows/ci.yml`（D037）：`windows-latest`，push `main` / PR / 手动触发；pnpm 12.16.1 + Node 24 + stable Rust（rustfmt、clippy）+ pnpm / Rust 缓存；先 `pnpm --dir frontend install --frozen-lockfile`、`pnpm --dir frontend build`，再 `scripts/check.ps1 -SkipInstall -Fast`。不跑 release build、VM 真机与发布；不改常驻运行时与依赖。README 加 CI badge 并更新“无 CI”限制。
- 验证：workflow YAML 解析通过；本地按同步骤跑通 → `FAST OK`（228 passed / 0 failed / 5 ignored，`check.ps1 -SkipInstall -Fast` 退出码 0）。尚未 push，GitHub 上首次真实运行待推送后确认；branch protection / required check 未开，当前仍只红绿不拦截合并。
- 下一步判断：等 013a 人工验收；验收后按 D036 先开 013b；内存另立「内存体检」小片（只测量不改代码）再做优化决策，不新建泛化的“内存优化”大片（参见 `docs/issues/0001-panel-open-memory.md`）。
- 2026-12-25 补记：CI 首次运行变绿；用户确认继续直接 push，不开 PR 拦截 / branch protection。GitHub 出现 Node.js 20 deprecated 警告，原因是 `pnpm/action-setup@v4` 的 action 运行时声明为 node20；已升至 `pnpm/action-setup@v6`（v6.1.1 的 `runs.using` 为 node24），pnpm 版本 12.16.1 不变。

## 2026-12-25 · 内存体检暂缓（非切片）

- 用户判断：功能还要继续做，此刻单独立“只测量不改代码”的内存体检 / 预算片，基线会与后续功能不符，暂不单开该片。
- 处理：`docs/issues/0001-panel-open-memory.md` 追加处理记录；各片继续保留内存实测证据；等用户给出硬指标或出现具体症状（常驻增长、销毁后残留等）再评估（D019 / D031 不变）。

## 2026-12-25 · 013b 按需读正文与深度补搜（read_page）（D036）

- 用时：约 4.5 小时（实现、读页/DoH/提示词修复、三轮固定评测、VM release 验收、门禁与文档）
- 结果：交付完成，tag `slice-013b`；254 passed / 0 failed / 6 ignored；完整 `scripts/check.ps1` 退出码 0 → `CHECK OK`（frontend build、fmt、clippy、release 均通过）。`CURRENT.md` 仍为“进行中”，待人工验收后由用户改为已完成。
- 改动：
  - 新增 `src/ai/web_page.rs`：仅公开 http/https，解析前及每次重定向前后校验本机/私网 IP 与域名；最多 5 次重定向、响应体 2 MiB、抽取 6000 字、单次读取有截止时间与取消；拒绝 PDF/图片/JSON 等非文本；去脚本/导航后抽主文（article/main 优先）与标题/站点/发布日期；`find` 先找同时含全部关键词的句子，找不到回退含部分关键词的句子，仍无命中回退正文开头 2400 字节选；内存 TTL 缓存 120 s / 16 条（LRU）；系统 DNS 为空/失败时走 `https://223.5.5.5/resolve` JSON DoH（A 不行再 AAAA，4 s 超时、32 KiB 上限，仍做私网校验；仅代理环境无法复核代理解析出的真实目标 IP，为已知边界）。
  - `src/ai/http.rs`：暴露响应头 `Location` / `Content-Type` 供重定向与类型判断。
  - `src/ai/tools.rs`：新增 `read_page`（url ≤2048、find ≤100）工具定义与参数校验、每回答读页硬上限 3 次；`CitationFilter` 只放行 `1..=证据数` 的 `[n]`，保留 Markdown 链接、不自动补引用/不编造。
  - `src/ai/engine.rs`：`web_search` + `read_page` 工具循环（每回答最多 4 次搜索、3 次读页，共享 20 s 预算与取消；按剩余额度动态提供工具；证据池 ≤8 且 `[n]` 跨轮稳定；读页后证据不足/冲突时可由模型补搜 1–2 轮）；读页完成/失败与补搜阶段发 `SearchStatus`（`reading`/`supplementing`）；`run_chat_worker_with` 新增 `allow_tools`/`allow_read` 支持固定管线回退与基线评测；模型把工具调用写进正文（DSML 全角竖线标记）时清屏回退固定管线，额度撤回后再次出现也回退一次、再次出现则改为错误提示，避免标记外泄；系统提示要求具体产品/标准/版本/奖项先检索、官方文档条件需读正文、有工具资料时关键事实必须带 `[n]`。
  - `src/ai/protocol.rs`、`frontend/src/lib/ai.ts`、`frontend/src/store/ai.ts`、`frontend/src/components/ChatView.vue`：检索状态行新增 `reading`/`supplementing` 阶段；`msg.status === 'interrupted'` 时隐藏检索状态行，停止后不再误显“检索失败，已按已有知识回答”。
  - 评测：新增 `eval/search-eval.json`（35 题，7 类各 5：proper_noun/follow_up/fresh/english/needs_body/no_search/fallback；needs_body 5 题要求读页+引用）与 `eval/search-eval-report.json`；`engine.rs` 新增 ignored `live_search_eval_manual`，支持 `FLOATLITE_EVAL_FILTER` / `FLOATLITE_EVAL_MODES` 子集调试，三模式 tools/search_only/fixed 共 95 次真实运行，记录搜索/读页调用数（闭包计数）、worker 日志解析的模型轮数、耗时与命中指标。
  - 文档：`docs/FILEMAP.md` 更新 web_page/engine/tools/http 条目；`TROUBLESHOOTING.md` 新增“只有系统代理、没有本地 DNS 的机器上 read_page 报 dns”；`SLICES/013b.md` 验收记录；`SLICES/README.md` 索引；截图 `docs/shots/013b-read-page.png`、`013b-conflict.png`、`013b-skydive-1.png`、`013b-skydive-2.png`、`013b-fresh-english.png`、`013b-no-search.png`、`013b-history-reopen.png`、`013b-stop.png`。
- 验收证据：
  - 单测：`cargo test --lib` 254 passed / 0 failed / 6 ignored；新增 `web_page` 17 测试（抽取/标题/实体、私网与重定向拦截、坏 URL/userinfo、重定向循环、非文本拒绝、响应上限、取消/deadline、find 全词/部分词/正文回退、缓存 TTL/LRU、抽取失败降级、DoH 解析与编码）；engine 新增读页证据复用/补搜/3 次上限/证据编号稳定/取消/DSML 回退/额度撤回回退，tools 新增 read_page 参数解析。
  - 固定评测（真实端点，95 次，640.47 s）：tools 30 题 pass 21 / answer 29 / evidence 19/25 / official 17/25 / 引用要求命中 21/25 / 有效 153/153 / 读页 5 要求 2 命中 / 无需搜索 5/5 / 平均搜索-读页 0.77-0.23 / 平均轮数 1.97 / 平均 11.29 s；search_only 30 题 pass 27 / answer 30 / evidence 22/25 / official 16/25 / 引用要求 22/25 / 有效 158/158 / 无需搜索 5/5 / 0.77-0 / 1.90 / 5.88 s；fixed 35 题 pass 10 / answer 33 / evidence 5/30 / official 3/30 / 引用要求 5/30 / 有效 46/46 / 无需搜索 5/5 / 0.14-0 / 1.14 / 3.57 s。分类见 `SLICES/013b.md`；`official_hit` 不参与 pass，引用有效率 100%，`search_only` 为同夹具近似 013a 基线。
  - VM release（最终二进制 2,471,936 字节，2026-12-25 16:38 构建；guest `C:\FloatLiteTest\floatlite-013b6.exe` pid 6080，真实端点，web_search=true）：读正文 `search: 网页读取完成 added=1 total=1 chars=2400 cached=false ms=13820`、两次 cached 216、`worker status=done rounds=4 calls=0 hits=1 searched=true ms=23500`，回答引用 SQLite public domain 原文并带来源 chip（`013b-read-page.png`）；来源冲突 Bitcoin 2008/2009 回答区分白皮书与创世区块并带引用（`013b-conflict.png`，该次读页 deadline 超时）；Skydive 首问 `rounds=3 calls=2 hits=8 ms=24994`，追问 `messages=3`、`rounds=3 calls=1 hits=8 ms=37637` 并带 `[4][6]` 与来源 chip（`013b-skydive-1/2.png`）；时效英文 2025 诺贝尔化学奖 `rounds=2 calls=1 hits=8 ms=22433`、英文三人与 `[5]`（`013b-fresh-english.png`）；无需搜索 1+1 `rounds=1 calls=0 hits=0 searched=false ms=627`（`013b-no-search.png`）；历史重开恢复 4 条消息与来源（`013b-history-reopen.png`）；流式期间 Esc → `ipc: Ai(Stop)`、工具检索取消、`worker status=interrupted rounds=1 calls=1 hits=0 searched=true ms=1699`，界面“回答中断/已停止生成/重新生成”且无检索失败误显（`013b-stop.png`）。013b3 上真实观察到 DSML 回退：`search: 模型把工具调用写进正文，回退固定管线`，随后 `worker status=done rounds=4 calls=1 hits=8 ms=41819`，最终回答带 `[3][6]` 无标记泄漏。日志未出现问题、检索词、URL、正文。
- 内存/残留（VM）：面板打开时为 8 进程 WS 157.8 MB / Private 120.7 MB（主壳 17.1、panel 5.9、6 个 FloatLite 相关 webview 42.7/1.3/5.3/16.8/4.0/64.7）；关闭 3 s 后 8 进程 WS 约 126.1 MB；空闲约 180 s 后仅主壳 5.0 MB / Private 7.8 MB，本应用 panel 与 6 个 webview 全部退出，`msedgewebview2` 回到系统 7 个；16:50:22 复核仅 `floatlite-013b6` pid 6080（WS 4.2 / Private 5.7 MB），`msedgewebview2` 仍 7。
- 教训 / 新坑：
  1. 模型可能把工具调用写成正文 DSML 标记而不是 `tool_calls`，预算耗尽后仍会写；必须视为协议回退并清屏，且回退只允许一次。
  2. 搜索与读页共享 20 s 预算，在“搜索 + 模型思考”后读页报 timeout/deadline 属预算设计；VM 本地 DNS 为空但走代理可访问时，系统解析失败需 DoH 兜底，不能把 dns 失败与超时混为一谈。
  3. `find` 多词全不命中原只回 600 字会读不到正文条件；改为全词句 → 部分词句 → 2400 字节选的降级顺序。
  4. `official_hit` 不宜作为 pass 硬条件（搜索通道未必返回官网）；真实模型对具体可核实事实常不主动搜索，提示词需强调但 `needs_body` 仍只有 2/5 题主动读页，读正文策略仍有提升空间。
  5. Esc 只在有活动会话（流式）时中断，答案完成后按 Esc 会关闭面板；VM 中断测试需在发送后 2 s 内按 Esc。
- 遗留：真实 VM 未单独跑“模型不支持工具”场景（fixed 评测 35 题与 mock 单测覆盖）；`needs_body` 固定评测仅 2/5 调用读页、长页定位依赖模型 `find`（`sqlite.org/wal.html` 在 013b4 只读到 Overview）；ISSUE-0001 仍 open（按用户决定暂缓内存体检）；下一片 014 本地只读工具与工具卡片（待开）。

## 2026-12-25 · 013b 人工复测反馈，先开 013c（文档阶段，未改代码）

- 用户反馈：人工实测搜索能力相比之前有提升但耗时更长；让 FloatLite 里的 AI 自评搜索能力也不完善；具体评测交给 AI。用户要求先别写代码，先写文档。014 暂停。
- 文档：新增 `SLICES/013c.md`（为什么 / 做什么 / 不做什么 / 验收与证据 / 文件 / 风险 + 本机 Copilot 边界）与 `eval/README.md`（题集与模式、运行命令、现行指标读法、013c 复测协议、保密规则）；`CURRENT.md` 指向 013c，`SLICES/README.md`、`SLICES/013b.md`、`SLICES/014.md`、`README.md`、`AGENTS.md`、`DEV.md`、`docs/FILEMAP.md` 同步。013b 改为已交付待验收 / 转 013c，不声称已完成。
- 本机 Copilot：只读检查发现 GitHub Copilot CLI 1.0.129（VS Code shim）与 `copilot --help` 的 `-p`、`--allow-tool` / `--deny-tool`、`--max-ai-credits` 等参数可用；文档记录为「草稿工、非验收证据、不读仓库/真实数据、禁用工具、需用户确认后按小批调用」。**当时未调用 Copilot CLI、未消耗额度**（同日随后按用户指示调用做只读复核，见下一节；分析时只开放只读工具并限定在仓库与公开评测材料）。
- 下一步：用户确认文档与 Copilot 范围后，先冻结基线并补测量（答案原文、读页成功/超时、阶段耗时、p50/p95），再做定向重复与最小修复；达标后 013b + 013c 一并人工验收。纯文档改动，本轮未跑 `check.ps1` 或评测，未改产品代码。

## 2026-12-25 · 013c 文档复核：Copilot CLI（gpt-6-luna）只读独立分析（仍是文档阶段）

- 用户指示：让我调用本机 Copilot 全面分析项目（怎样解决搜索能力太弱），要求用提示词尽量让它选择更强的 gpt-6-luna；不吝惜额度。先写文档、先别写代码仍有效。
- 调用：GitHub Copilot CLI 1.0.129；工作目录=仓库，仅提供 `view`/`rg`/`glob` 只读工具（`--available-tools view rg glob --allow-tool read`），无写/命令/网络。用 `%TEMP%` 任务文件 + 短提示（避免长命令行换行启动失败）；初始 stdin 方案没有把任务内容送给模型，那次 1 次调用作废。最终有效运行：40 次工具调用、9 次模型调用、约 679 s、1 premium request、0 文件改动；输出 `%TEMP%loatlite-copilot-analysis-2.jsonl`，最终回答 4504 字（`…-final.md`）。
- 模型：直接 `--model gpt-6-luna` 返回 "not available"；Fusion High/Max 在当前 plan 被禁用；`--model auto --auto-tier intelligence` + 任务提示明确写「高难度深度分析、优先 gpt-6-luna」后，`session.auto_mode_resolved` 记录 `chosenModel=gpt-6-luna`、`availableModels=[gpt-6-luna]`，全部模型字段为 gpt-6-luna。模型自己在首行报「Auto/系统未披露」，与路由元数据不符——以 CLI 路由事件为准（模型自报不可靠）。
- 有效发现（已核实并写入 [SLICES/013c.md]、[eval/README.md]、[CURRENT.md]）：(1) 评测在同一进程按 tools→search_only→fixed 顺序跑，搜索查询缓存 `QUERY_CACHE` 进程级 300 s 且测试不清；tools 段约 338.8 s、search_only 段约 176.4 s，按报告逐题 ms 估算 22/30 个 search_only 题与对应 tools 题起始间隔 <300 s，后跑可能命中缓存 → 现行 11.29 s vs 5.88 s 不能直接当归因于读页的净成本，需要先隔离缓存/平衡顺序再冻结基线；(2) 现行 `pass` 混质量与流程，不能作唯一质量门槛；读页目标要核对“读成功且引用了摘要外关键事实”，不奖励无价值多读；(3) 3 次重复只是探索性下限，p95 在这么小样本下不稳定，报告逐题配对与区间；(4) ≤3 s 是暂定产品目标，不是 D036 硬约束，不能为它硬砍可重复质量收益；(5) 先补答案/读页结果/阶段耗时测量再改行为，不先扩预算/换模型或通道/改抽取。
- 未直接采纳：模型建议“未读但摘要够也可算过”（只能作质量口径；关键结论需核对正文时流程合规仍单列）；“Rust 先按原问句确定性检索 / read_page 等搜索后再开放”属候选策略实验，D036 目前是模型自决搜索，若做门控需单独设计、误触发评估与决策记录，并先做 prompt-only 对照。
- 本轮仍只改文档，未改产品代码、未跑评测或 `check.ps1`；Copilot 输出只是外部意见，不作验收证据。下一步：用户确认后按修订后的 `eval/README.md` 先做缓存隔离与测量补齐，冻结基线后再小步修复。

## 2026-12-26 · 013c 评测 v2、干净基线、prompt-v1/prompt-v2 实验（进行中，未提交）

- 评测 v2（`src/ai/engine.rs`、`src/ai/search.rs`）：每次 attempt 前 `clear_query_cache()`+`web_page::clear_cache()`；按 case index 旋转模式顺序；新增 `answer`/`answer_truncated`/`sources_detail`/`tool_trace`（search/read 的 ok/ms/kind/reason/cached）、`read_ok`/`read_timeouts`/`read_failed`/`read_cache_hits`/`read_success_required_hit`、`search_errors`/`search_cache_hits`、`search_ms`/`read_ms`/`model_ms`（残值），聚合加 p50/p95（nearest-rank）等；报告 version 2；新增单测 3 个（257 passed / 6 ignored，fmt/clippy 通过）。`eval/README.md` 同步 v2 口径。
- 干净基线（2026-12-26 13:19，deepseek-v4.1-flash-1214，95 次真实调用，617.56 s，exit 0，attempts 全 1；`eval/runs/013c/baseline-20261226-1308.report.json` + `.log`；旧 v1 报告保存为 `eval/runs/013c/013b-baseline-v1.json`）：tools pass 23/30、answer 30/30、evidence 21/25、citation_required 21/25、read 要求 2/5（成功 1/5）、平均 9.27 s（p50 6.92 / p95 29.11）、平均 search/read/other 4.90/0.71/3.66 s；search_only pass 26/30、answer 29/30、evidence 21/25、citation 22/25、6.95 s（p50 6.02 / p95 16.84）；fixed 10/35、3.73 s。相对 v1 旧数字，search_only 的 5.88 s 在清缓存后变 6.95 s，tools-search_only 差从 +5.41 s 收窄到 +2.32 s；旧「读页使耗时翻倍」判断被高估。
- 基线诊断：tools 的答案/证据/引用与 search_only 基本持平（30 vs 29、21=21、21 vs 22），pass 23<26 主要来自 needs_body 的 3 个读页要求、english-03 零搜索（proper-01 反向 tools 通过）；读页共 5 次（2 成功都在 body-03，3 次 Timeout：body-02、english-04×2）；零搜索引用题 tools proper-03、english-01/03/05；search_only proper-03、english-01/05。主要矛盾是工具调用合规与读页超时，不是已搜索题的召回质量（已搜引用题 21/21 evidence 命中）。
- prompt-v1（仅改 `SEARCH_TOOL_PROMPT`，当前保留）：14 题定向子集 tools pass 7→14、search_only 10→12、tools 平均 9.15→12.92 s。全量（13:37，613 s，95 次，exit 0，attempts 全 1；`eval/runs/013c/prompt-v1-full-20261226-1327.report.json` + `.log`）：tools pass 27/30、answer 29/30、evidence 22/25、citation_required 24/25、valid 158/165、read 要求 5/5 成功 4/5、read 调用 17（11 ok/5 timeout）、平均 10.88 s（p50 5.67 / p95 31.21）、search/read/other 2.74/3.82/4.32 s；search_only pass 29/30、answer 29/30、evidence 24/25、citation 25/25、valid 154/154、平均 5.78 s（p50 5.71 / p95 10.47）。零搜索引用题 4→0；read 扩到非正文题（follow/fresh/english 等）是延迟主因，tools 仍低于 search_only（27<29、evidence 22<24、citation 24<25）；tools body-05 sources=0 而回答含 7 个引用 → citations_valid 0/7（其余 158 全有效），疑似 worker/来源回填异常，待查；同日单独重跑 body-05 tools（22 s）得到 sources=8、valid 9/9、pass=true，未复现，记为偶发待查。
- prompt-v2（继续收窄 read_page：简单事实摘要够就不读、优先官方 URL、同 URL 不重复读、无来源不标 [n]）：14 题子集 256 s（`eval/runs/013c/prompt-v2-20261226-1339.report.partial.json`）tools pass 14→10、read 调用 11→5、body-01/02 不读而 fail、平均 12.92→10.37 s（对 search_only +2.54 s）；以丢掉 needs_body 读页合规为代价，**不接受，已回退到 prompt-v1**。v2 search_only body-03 也见 sources=0 异常。
- 独立 Copilot 只读审查 harness（gpt-6-luna，约 5.4 min）：认可隔离与 p50/p95；指出 state=error 重试只保留最后一次 attempt、`full_run` 依模式顺序、`search_cache_hits` 是命中查询条数、`read_ok` 未含 matched、报告缺题目要求备注、`model_ms` 是残值——已写入 `SLICES/013c.md` / `eval/README.md` 的遗留说明；本基线 attempts 全 1，不受重试问题影响。
- 当前：工作树含评测 v2 + prompt-v1（实验性、未提交、未验收）；`SLICES/013c.md`、`eval/README.md`、`README.md` 已记录；未跑完整 `scripts/check.ps1` / VM 实测。下一步：查 sources=0 异常；在保留 prompt-v1 搜索/读页覆盖的前提下，减少非正文读页与读页超时，收紧到耗时/质量门槛后再谈 013b+013c 验收。

## 2026-12-26 · 013c 续：prompt-v3 与 copilot-luna 咨询（进行中，未提交）

- 按用户新加的 `copilot-luna` skill 用 `scripts/invoke-copilot.ps1` 做只读咨询：`STATUS=OK`、`MODEL=gpt-6-luna`、chosen/call/assistant 均为 gpt-6-luna，155.1 s，1 premium request，view×9/rg×10；建议「先收紧 read_page 触发，再做同一 20 s 内预算重排；不要先加时/代码硬门控；按『所问内容是否被摘要直接支持』判定」。输出仅第二意见。
- prompt-v3（当前工作树，仅改 `SEARCH_TOOL_PROMPT`）：题目点名具体官方文档/公告/标准/RFC/官方博客/手册且询问其中版本/事实/结论/条款/字段/格式/标识/完整清单/原文，或摘要不足以确认时必须读；无点名文档的简单名称/缩写/事实且摘要已支持时不读；优先官方来源、同 URL 不重复读、无来源不标 [n]。仍保留 v1 的搜索规则。
- prompt-v3 子集（14 题，295 s，`eval/runs/013c/prompt-v3-20261226-1449.report.partial.json`）：tools pass 13/14、search_only 14/14；tools read 调用 9（8 ok / 1 timeout），needs_body 5/5 读，其中 4/5 读成功；平均 12.66 s（对 search_only +4.37，子集噪声大）。
- prompt-v3 全量（15:04，586 s，95 次，exit 0，attempts 全 1；`eval/runs/013c/prompt-v3-full-20261226-1454.report.json` + `.log`）：tools pass 27/30、answer 29/30、evidence 22/25、citation_required 24/25、valid 164/176、read 5/5 调用/3/5 成功、read 调用 8（4 ok/3 timeout/4 failed）、平均 8.48 s（p50 5.95/p95 27.77；搜索/读页/其余 2.63/2.04/3.81）；search_only pass 29/30、answer 29/30、evidence 24/25、citation 25/25、valid 168/168、平均 6.94 s（p50 6.20/p95 14.50）。相对 v1，pass/evidence/citation 相同，读调用 17→8、超时 5→3、平均 10.88→8.48 s，平均耗时差对 search_only +5.11→+1.54 s（暂定 ≤3 内）；但 pass 27<29、evidence 22<24、citation 24<25 仍低于同批 search_only；v3 的 needs_body 5/5 调用读页，其中读成功的是 body-01/04/05（3/5），body-02/03 timeout，刚好达到 ≥3 成功的下限。
- v3 tools 失败：proper-01（answer/evidence 错，search_only 也失败）、fresh-03（答案对但 evidence 错，检索源问题）、body-03（再次 `sources=0`，答案带 12 个 [n]，citations_valid 0/12，且读页 timeout）。`sources=0` 已跨 v1/v2/v3 出现 3 次（v1 body-05、v2 search_only body-03、v3 body-03），单次偶发，需查 worker Reset/来源回填路径；这也是 citations_valid 164/176 的来源，不能全归因于模型。
- 验证：v3 后 `cargo test --lib` 257 passed / 6 ignored、fmt 通过；clippy 将在收尾再跑；完整 `scripts/check.ps1` 与 VM 未跑；未 commit。当前保留 prompt-v3 + 评测 v2。下一步：查 `sources=0`、重复确认 v3 稳定性/读成功，达标后跑全量、check 与 VM，再请人工验收 013b+013c。

## 2026-12-26 · 013c：sources=0 根因（harness Reset）修复 + prompt-v3 重跑全量

- 根因：评测 harness 的 `WorkerEvent::Reset` 分支在 `answer.clear()` 时也 `sources.clear()`，而前端 `delta_reset` 只清正文、来源由 `search_status done` 另行维护（`frontend/src/store/ai.ts:564-569, 496-512`）。工具轮附带文字/协议回退发 Reset 后不再有 SearchStatus Done，于是报告误记 sources=0，答案却带 [n]。**改 harness**（`src/ai/engine.rs` eval 事件收集处）只清正文、保留 sources 并加注释；产品代码不变。
- 验证：body-03 tools 单跑 22 s → sources=8、valid 8/8、pass=true。重跑全量后所有 95 例 `citations_valid == citations_total`（tools 177/177、search_only 181/181），无 sources=0 异常。
- 全量 prompt-v3 + Reset 修复（15:25，606 s，95 次，exit 0，attempts 全 1；`eval/runs/013c/prompt-v3-fix-full-20261226-1514.report.json` + `.log`）：tools pass 28/30、answer 30/30、evidence 24/25、citation_required 25/25、valid 177/177、no_search 4/5、read 5/5 调用/3/5 成功（body-01/03/04 成功；body-02/05 timeout）、read 调用 10（7 ok/3 timeout）、平均 9.77 s（p50 6.08/p95 26.70；搜索/读页/其余 3.47/2.28/4.02）；search_only pass 28/30、answer 30/30、evidence 24/25、citation 25/25、valid 181/181、no_search 4/5、平均 6.21 s（p50 6.23/p95 13.13）；fixed 10/35、3.58 s。
- 质量四项与同批 search_only 持平；剩余问题：平均耗时差 +3.56 s 略超 ≤3 s；no_search 各 4/5（tools nosearch-05、search_only nosearch-03 过度搜索，题不同）；fresh-03 的 evidence_hit=false 是 `evidence_terms` 仅英文 nobel/literature 而 8 个来源全中文的误判（两模式同 fail）；non-body 读页 3 次（proper-03、follow-04、english-04）仍存在。未 commit；cargo test 257 passed / 6 ignored，fmt/clippy 将收尾复跑；完整 check.ps1/VM 未跑。
- 下一步：修 fresh-03 evidence 量具（同步重算旧基线）、减掉非正文读页/超时到 ≤3 s 内并保住 no_search 5/5；然后重复评估、完整 check 与 VM 验收。

## 2026-12-26 · 013c 续：fresh evidence 词表修正 + prompt-v4 全量（当前保留，未验收）

- 量具：`eval/search-eval.json` fresh-01/02/03 的 `evidence_terms` 补中文同义词（诺贝尔/物理学/化学/文学）；原因：中文来源不含英文 nobel/literature，v3-fix 的 fresh-03 两模式误判；旧报告仍是旧词表数字；新词表下 v3-fix fresh-03 evidence 转 true、pass 28→29（both modes）。
- prompt-v4（仅提示词）：删「不确定时宁可搜索」；明确无搜索情形（纯数学/翻译/常识/无具体产品标准时效的纯概念解释/生成小段示例代码）；读页补「点名产品名≠点名文档，简单缩写/名称/谁维护且摘要够时不读」；保留点名文档必读。
- v4 子集（18 题，335 s，`eval/runs/013c/prompt-v4-20261226-1549.report.partial.json`）：tools 18/18、search_only 18/18、no_search 5/5、read 9 次 8ok/1timeout、needs_body 5/5 读且 5/5 有 Ok；avg 11.07 vs 7.51。
- v4 全量（16:04，537 s，95 次，exit 0，attempts 全 1；`eval/runs/013c/prompt-v4-full-20261226-1555.report.json` + `.log`）：tools pass 29/30、answer 30/30、evidence 25/25、citation_required 25/25、valid 171/171、no_search 5/5、read 要求 4/5 调用/3/5 成功、read 调用 11（8 ok/2 timeout/3 failed）、平均 7.81 s（p50 4.99/p95 25.82；搜索/读页/其余 2.17/1.93/3.71）；search_only pass 30/30、answer 30/30、evidence 25/25、citation 25/25、valid 178/178、no_search 5/5、平均 5.62 s（p50 5.13/p95 11.81）；fixed 10/35、3.81 s。
- tools 唯一失败 body-01：answer/evidence/citation 均对，仅未调 read_page（read_required_hit=false；与允许 needs_body ≥4/5 的下限冲突）。读页成功 body-03/04/05=3/5；body-02 timeout；body-01 未读；非正文 follow-03 3 次、follow-04 1 次仍多读。质量 answer/evidence/citation 已与 search_only 持平，平均差 +2.19 s 回到 ≤3 内；但 pass 29<30，不能称完成。未 commit；cargo tests 257 passed/6 ignored（v4 编译后跑过），clippy/fmt 收尾再跑；完整 check.ps1/VM 未做。

## 2026-12-26 · 013c：v4 二次全量 + prompt-v5（点名文档优先读）全量（当前保留）

- v4 第二次全量（16:18，499 s，95 次，exit 0，attempts 全 1；`eval/runs/013c/prompt-v4-repeat-full-20261226-1610.report.json`）：tools pass 29/30、answer 30/30、evidence 25/25、citation 25/25、valid 162/162、no_search 5/5；本次只差 body-04 没读页；read 4/5 调用、3/5 成功、8 次（6 ok/1 timeout/2 fail）、平均 7.15 s（p50 5.41/p95 23.25）；search_only 30/30、answer/evidence/citation 30/30·25/25·25/25、平均 5.74 s（p50 5.90/p95 12.13）。两次 v4 各只差一个 needs_body 漏读（body-01 / body-04）。
- prompt-v5（当前工作树，仅提示词）：在读页规则中明确——点名官方文档/标准/RFC/公告/官方博客/手册并询问其中版本/事实/结论/条款/字段/格式/标识/列表/原文时，**必须读，且优先于「简单事实不读」的例外**；只有 read_page 实际失败才说明缺口继续答。搜索规则无改动。
- v5 needs_body 定向三次（tools，5 题/次；`prompt-v5-body-r1/2/3-20261226-1619.report.partial.json`）：三次 pass/answer/evidence/citation 都 5/5；read 调用 5/5；read 成功 5/5、4/5、5/5；5 题平均 17.25/17.92/18.39 s；body-01 三次都读。
- v5 全量（16:34，569 s，95 次，exit 0，attempts 全 1；`eval/runs/013c/prompt-v5-full-20261226-1625.report.json` + `.log`）：tools pass 30/30、answer 30/30、evidence 25/25、citation_required 25/25、valid 139/139、no_search 5/5、needs_body 5/5 调用/3/5 成功（body-02/05 timeout）、read 调用 9（6 ok/3 timeout）、平均 8.55 s（p50 5.52/p95 28.10；搜索/读页/其余 2.16/2.42/3.97）；search_only pass 29/30（proper-01 失败）、answer 29/30、evidence 24/25、citation 25/25、valid 176/176、no_search 5/5、平均 6.06 s（p50 5.74/p95 15.70）；fixed 10/35、3.69 s。
- 对照 CURRENT 量化门槛：tools 各项质量 ≥ search_only（pass 30≥29、answer 30≥29、evidence 25≥24、citation 25=25）、no_search 5/5、needs_body 5/5 调用且 3/5 成功、零搜索引用题 0、citations 全部有效、平均耗时差 +2.48 s ≤3 s，且 tools 平均低于干净基线 9.27 s、p50 5.52 vs 5.74。**这一轮量化门槛全满足**；残留：读成功 3/5 触线、body-02/05 超时、p95 28.10 vs 15.70、单次 v5 全量、非正文读页 3 次（proper-01 超时、proper-05、follow-05）。
- 仍只改代码/文档未 commit；完整 `scripts/check.ps1` 已启动（后台）与 Win11 VM 实测尚未完成；CURRENT 仍进行中，等证据齐后请人工验收。

## 2026-12-26 · 013c：完整 check.ps1 CHECK OK + Win11 VM release 实测（待人工验收）

- 完整 `scripts/check.ps1`（非 -Fast）退出 0，输出 `CHECK OK`，59 s；257 passed / 6 ignored，release 构建完成；完整日志归档 `eval/runs/013c/check-v5-20261226-1635.log`。
- 恢复原先挂起的 Win11-FloatLite（`vmrun start ... nogui`），host 启动 `vm-proxy.py`；部署 `target/release/floatlite.exe` 到 VM `C:\FloatLiteTest\floatlite-013c.exe`，用 VM 现有 real 配置（deepseek-v4.1-flash-1214，web_search=true）运行 release。hotkey 打开面板，剪贴板输入问题并回车；每问前点「+」新会话。
- VM 5 问结果（答案全部正确）：
  1. Python 3.13 What's New 被移除 dead batteries 模块：搜索 1 次 hits=8，read_page 1 次 Timeout，worker done ms=23656；回答列出 19 个模块；截图 `docs/shots/013c-vm-body-python313.png`。
  2. 2025 诺贝尔化学奖：搜索 1 次 hits=8，worker done ms=7082；正确（北川进/罗布森/亚吉）；截图 `docs/shots/013c-vm-fresh-nobel.png`。
  3. 写 Rust i32 加法函数：`worker status=done rounds=1 calls=0 hits=0 searched=false ms=2741`；无搜索/无引用；截图 `docs/shots/013c-vm-nosearch-rust.png`。
  4. Rust 1.85.0 稳定哪个 edition：搜索 1 次；`网页读取完成 added=0 total=8 chars=38 cached=false ms=13517` 后又 timeout；done ms=23796；回答 Rust 2024；截图 `docs/shots/013c-vm-body-rust185.png`。
  5. RFC 9114 HTTP/3 ALPN：搜索 1 次；read_page 1 次 timeout；done ms=25578；回答 h3；截图 `docs/shots/013c-vm-body-progress.png`、`013c-vm-body-rfc9114.png`。
- VM 实测注意：这几次 read_page 都未取得可用正文（超时/38 字后空），答案均靠搜索摘要且正确；host 评测读成功 3/5，不能由 VM 代替。原因未定位（可能 VM 经 proxy 的网络/耗时）；人工验收请留意。
- 内存/残留：面板打开时 floatlite-013c 主进程 WS≈10MB/Private≈7MB，面板进程 6/4MB；FloatLite 的 WebView2 helper 6 个合计 WS≈97MB。强制结束主进程 4 秒后：无 floatlite 进程，剩余 7 个 msedgewebview2 全部是 Windows SearchHost（command line `--webview-exe-name=SearchHost.exe`），FloatLite 归属 0 —— 无 FloatLite WebView/面板残留。
- 当前状态：prompt-v5 + 新词表 + harness v2/Reset 修复；全量质量/耗时门槛单轮满足；完整 check 与 VM 实测已留证；`CURRENT.md` 仍「进行中」，013c 未提交，待用户人工验收。

## 2026-12-26 · 013c：用户人工复测反馈，剩余问题后置为 ISSUE-0031–0033（未验收/未提交）

- 用户人工测试后，因只能看软件外表，直接与 FloatLite 内智能体对话；智能体自评“不能判定整体达标”：本轮 1 次检索成功、2 次读页全超时；只看到当日新闻里约 8 条中 6 条是无关搜索接入/评估技术文章；第二组检索返回「联网搜索次数已达上限」；看不到阶段耗时、样本量、eval 报告、check.ps1 和 VM 截图/残留，也没有调用 Copilot。完整要点已写入 `SLICES/013c.md` 的“用户人工复测反馈”小节。
- 对照：该自评是单个对话样本、看不到 host 95 例 v5 全量（tools 30/30、needs_body 5/5 调用/3/5 成功、平均差 +2.48 s、完整 check CHECK OK、VM 5 问与截图皆已归档）；但 VM 经代理 read_page 多次 timeout/空正文、时效新闻相关性低、多查询触发上限是实际缺口。
- 用户结论：相比之前从问答看，搜索能力显著提升；“反复修改也解决不了问题，这些可以先放到以后处理”。据此**停止本轮继续调 prompt/预算/词表**；新建 `docs/issues/0031-vm-read-page-timeouts.md`、`0032-news-relevance-precision.md`、`0033-multi-query-search-limit.md`（均 deferred，index 水位更新至 0033/next 0034）。`CURRENT.md` 仍“进行中”，未 commit/tag，待用户明确是否收口验收。
- 教训：产品内智能体没有 host 评测/门禁的可见性，不能用它的自评替代工程证据；以后需要把“对话内可观测的体验”和“评测/门禁证据”分开说明，并让验收者能直接看到指标/截图；遗留不用反复调参硬追单次数字。

## 2026-12-26 · 013c 人工验收通过，013b+013c 一并收口

- 用户亲自人工测试并与 FloatLite 内智能体对话后，确认收口 013c；认可搜索能力相比之前显著提升。对话内智能体只看局部样本，未覆盖 host 评测/门禁/截图；用户决定将剩余问题后置处理。
- 最终结果：评测 v2（缓存隔离/模式轮转/答案与来源/tool_trace/阶段耗时/p50/p95）+ sources Reset 修复 + fresh evidence 中文词表 + prompt-v5；v5 全量 tools pass 30/30、平均 8.55 s（对 search_only +2.48 s），needs_body 5/5 调用、3/5 成功，完整 `scripts/check.ps1` → CHECK OK（59 s，257 passed / 6 ignored），Win11 VM release 实测 5 问答案均正确并留 `docs/shots/013c-*.png`，无 FloatLite WebView 残留。
- 收口后 013b 与 013c 均标记完成；遗留 VM/代理 read_page 超时（ISSUE-0031）、时效检索相关性（ISSUE-0032）、多查询搜索次数上限/缓存隔离（ISSUE-0033）为 deferred，后续单独处理。`CURRENT.md` 状态已按用户确认改为已完成；014 待开（未在本轮启动）。

## 2026-12-26 · 013d：检索等待状态卡与可展开来源列表（实现完成，待人工验收）

- 用户反馈：搜索完成但 AI 还没出字时，页面只剩「已完成搜索，找到 8 篇资料」+ 孤立绿色光标 + 大片空白，不好看。用户确认范围：整个「搜索中 → 阅读/补搜 → 整理 → 正文」过程；想要更克制但有层次；来源保留为可点击列表；可参考豆包 / DeepSeek。
- 观察参考：豆包网页版未登录公开聊天中，检索摘要行是「搜索 1 个关键词，参考 5 篇资料」带展开箭头，正文直接从其下开始；DeepSeek 网页版同以「已搜索到 N 个网页」作可展开摘要。仅借鉴「阶段摘要 + 可展开来源」，视觉继续用 FloatLite 瓷白松石 tokens。
- 实现（纯前端，不改 Rust / 协议 / store / 日志）：新增 `frontend/src/components/SearchActivity.vue`，按 `phase` 显示搜索资料 / 补充搜索 / 阅读网页 / 完成 / 失败的轻量状态卡（图标、辅助说明、进度条、动画，支持 `prefers-reduced-motion`）；检索完成待答时显示「正在整理资料，准备回答」，来源默认展开为两列可点击卡片（编号、标题、域名；点击走既有 `open_url`）；首字到达后自动收起为单行摘要、仍可手动展开；历史来源默认收起可展开。`ChatView.vue` 的检索模型保留 `reading` 等无来源快照下的已保存 sources 回退；`MarkdownBody.vue` 仅在正文可见时追加光标；无检索的空正文显示轻量「正在思考」；来源列表展开不强行滚动到底部。`Icon.vue` 增加 `external` 图标；`docs/FILEMAP.md` 同步。
- 验证：`pnpm --dir frontend typecheck` / build 通过；完整 `scripts/check.ps1` 退出 0 输出 `CHECK OK`（257 passed / 6 ignored，含 release 构建）。host headless Chrome 705×1060 与 420×700 以合成事件逐态截图/断言：搜索中、补充搜索、完成待答（8 张来源默认展开、无光标）、完成后再阅读（8 张来源仍在、无闪烁）、首字到达（自动收起、1 个光标）、手动展开（8 张）、历史折叠/展开、失败、普通等待、窄屏无横向溢出。截图 `docs/shots/013d-01-searching.png`、`013d-03-done-waiting.png`、`013d-04-reading-with-sources.png`、`013d-05-streaming-collapsed.png`、`013d-06-streaming-expanded.png`、`013d-07-history-collapsed.png`、`013d-08-history-expanded.png`、`013d-09-thinking.png`、`013d-10-failed.png`、`013d-11-narrow-waiting.png`。
- 限制：预览用合成数据且浏览器无 `window.ipc`，点击来源只验证了降级 toast「无法打开链接，请手动复制」；真实系统浏览器打开、WebView2 字体/动效与真实端点交互尚未在 Win11 VM release 复测（D027）。`CURRENT.md` 保持进行中，待用户人工验收；014 仍未开。

## 2026-12-26 · 013d 人工验收通过，收口

- 用户确认已人工验收完成，013d「检索等待阶段的状态层次与可展开来源列表」收口。实现提交 `30abcf9`（纯前端：SearchActivity / ChatView / MarkdownBody / Icon，附文档与 11 张合成状态预览），未改 Rust / 协议 / store / 日志。
- 证据沿用实现提交：完整 `scripts/check.ps1` 退出 0、输出 `CHECK OK`（257 passed / 6 ignored，含 release 构建）；705×1060 与 420×700 合成事件预览覆盖搜索中、补搜、阅读、完成待答、流式折叠/展开、历史折叠/展开、失败、普通等待。D027 真机/VM release 人工交互验收由用户完成，未记录新增问题。
- 状态：`CURRENT.md` 改为「已完成」，`SLICES/013d.md` / `SLICES/README.md` / `AGENTS.md` / `README.md` 已同步；tag `slice-013d` 随收口文档提交移至收口提交。下一片 014 本地只读工具与工具卡片待开（未在本轮启动）。

## 2026-12-27 · 014 本地只读工具与通用工具卡片（实现完成，待人工验收）

- 用户确认继续主线（不先清 deferred 积压）；014 开工并完成实现。范围：纯 Rust 本地只读 `calculate` / `convert_units` / `solve_equations` / `current_datetime`，接入 013 工具循环（联网关闭也可用，每次回答本地调用最多 8 次，结果只进当轮请求），assistant 可选 `tools` 痕迹（≤8、仅本地工具、不参与后续上下文/上下文估算/日志正文），以及前端 `ToolActivity.vue` 可展开卡片与 `tool_trace` 实时事件。
- 约束保持：不改搜索逻辑/预算/提示词，不引入运行时/新依赖（仅启用现有 windows crate 的 Win32_System_SystemInformation feature 以读本地时间）；不执行代码/文件/终端；旧会话无 tools 键兼容。
- 验证：local_tools 10 项、engine 5 项、history 1 项、protocol 1 项新单测；完整 `scripts/check.ps1`（非 -Fast）退出 0、输出 `CHECK OK`（274 passed / 6 ignored，含 release 构建）；fmt/clippy 通过；前端 typecheck/build 通过。Host headless Chrome 705×1060 与 420×700 合成事件预览逐步断言：等待默认展开、正文到达自动收起、Enter/Space 手动切换、历史默认收起/展开 4 工具、错误态、窄屏无横向溢出（418=418，body 420）、无工具普通等待仍显示「正在思考」；8 张截图见 `docs/shots/014-*.png`。
- 独立审查：让 Copilot `gpt-6-luna` 对 014 工作树做只读代码审查（约 497 s，1 premium request，模型门禁通过）。它指出并已修复：二元一次方程组由采样拟合改为 AST 严格线性化（拒绝未知数乘积/高次幂/变量分母/非线性函数）；二次与方程组容差改为相对系数尺度；数值求根补中点与切触根局部极小化（`((abs(x)-1)^2)=0`）；ChatView 消息 key 含 session id/created_at（切会话不再复用旧工具卡的展开状态）；历史只接受四个本地工具名且参数拒绝额外键；工具输出限高滚动。补测 1 项并重跑完整门禁 → 274 passed / 6 ignored、`CHECK OK`；会话切换预览额外确认旧会话手动展开后切到新会话工具卡恢复默认收起。
- 限制/待人工：未在 Win11 VM release 或真实端点验证 function calling/WebView2 渲染/重启链路；数值回退仍是有界扫描/局部极小，不保证找到所有根（范围外、区间边界或极窄根可能漏）；按 D027 由用户人工验收，`CURRENT.md` 保持进行中；013c 遗留 ISSUE-0031–0033 仍 deferred。

## 2026-12-27 · 014 人工验收通过，收口

- 用户确认已完成 014 人工验收，并同意收口、提交、推送。014（本地只读工具与工具卡片，实现提交 `b11cc8a`）收口，未记录新增问题。
- 最终交付：`calculate` / `convert_units` / `solve_equations` / `current_datetime` 纯 Rust 只读工具（联网关闭也可用、每次回答最多 8 次、结果只进当轮请求）；assistant 可选 `tools` 痕迹与 `ToolActivity.vue` 可展开卡片；完整 `scripts/check.ps1` → `CHECK OK`（274 passed / 6 ignored，含 release 构建）；8 张 host 合成预览截图 `docs/shots/014-*.png`；Copilot `gpt-6-luna` 独立审查发现的 4 项中等问题已修复并复验。
- 状态：`CURRENT.md` / `SLICES/014.md` / `SLICES/README.md` / `AGENTS.md` / `README.md` 同步为完成；tag `slice-014` 指向本次收口提交。当前无进行中切片，下一片待定；013c 遗留 ISSUE-0031–0033 仍 deferred。

## 2026-12-27 · 015 · read_page 慢 DNS 根因定位与有界预检（ISSUE-0031）

- 结果：完成（用户委托 AI 做 VM 验收并授权提交推送）。根因：VM 无直连 DNS 时 `to_socket_addrs` 同步阻塞约 12 s 且不受 deadline 约束；读页入场仅剩 2.8–16.7 s，11/15 次在 DoH/fetch 开始前撞 deadline；旧 `chars=38` 是 `find` 摘句，host 也有大页慢响应超时。
- 交付：`src/ai/web_page.rs` 系统 DNS 预检改为短期线程 + 1.5 s 超时，超时/失败走现有有界 DoH（公开 IP/逐跳校验不变）；`http.rs`/`web_page.rs` 隐私安全分阶段日志与 3 个单测；D038 测试网络分层（VM 默认经主机 DNS 转发，慢 DNS 按需小测；脚本在 `D:\VMs\Win11-FloatLite` 不进仓库）。
- 实测：修复前 host 4 轮有 ok 的题 3/5、4/5、3/5、5/5；仪表化 VM 5 轮 25 次读页调用仅 3 次 ok（11 次 DNS 后 deadline、11 次 fetch timeout）。修复后 VM 正常 DNS 5 题 3/5 读成功（与 host 基线持平，body-02 大页仍 fetch timeout、body-03 模型未读）；慢 DNS 小测 body-01：sys 1506 ms error(-4) → DoH 175 ms → fetch 818 ms → ok 2507 ms；body-02 慢页仍 fetch timeout；驱动第 3 题未发出，慢 DNS 完整轮未完成。
- 门禁：最终 `scripts/check.ps1` 退出 0 输出 `CHECK OK`（277 passed / 6 ignored，release 构建通过）；一次并行测试中旧的 `http::tests::maps_connection_failure` 偶发 WinHTTP Timeout 12002，单跑与再次完整门禁均通过。
- 遗留：ISSUE-0031 保留 deferred（大页/慢响应 + 慢 DNS 完整轮复测）；0032/0033 仍 deferred。证据与细节见 `SLICES/015.md`、`eval/runs/015/`。

## 2026-12-27 · 016 · 划词结果卡底部追问输入框中文 IME 修复（实现完成，待人工验收）

- 问题：用户报告划词翻译/总结完成后，结果卡底部「继续追问…」输入框只能输入英文（新开 ISSUE-0034）。
- 根因：`src/app.rs` 在壳主线程调用 `ImmDisableIME(0)`（003/D016 的内存取舍，当时壳不承载聊天输入）；006c 起追问 EDIT 由壳主线程创建，线程级禁用 IME 使其无可用输入法上下文、无法合成/上屏中文。面板子进程在禁用之前分流，不受影响。
- 修复（`src/app.rs`）：移除 `ImmDisableIME(0)` 调用/import/旧注释，壳主线程不再禁用 IME；面板按需子进程架构不变。D039 记录取舍：只有实际在追问框使用中文输入法时，输入法模块才按需加载进壳并保留到退出。未新增单测（IME 合成只能真机验证）；`ime_composing`/Enter 拦截逻辑不变。
- VM 实测（Win11 VM，2258×1360/96 DPI，仅 zh-Hans-CN Microsoft Pinyin、无搜狗；release；真实端点经 host proxy）：翻译结果卡点击底部 EDIT 后 `nihao` 出现候选条、空格上屏「你好」（`docs/shots/016-vm-composing.png` / `016-vm-composer-zh.png`）；合成中 Enter 不提交（EDIT 留 `nihao`、卡片保留、无 panel）；上屏后 Enter 提交 → 卡片关闭、panel 子进程启动、日志 `selection: ask dispatched` + `ipc: Ai(Ask …)`；总结路径 `shijie`→「世界」，Esc 关闭后 EDIT 隐藏清空、卡片隐藏。最终门禁后构建（SHA256 `68DB1B1E…`，与 VM `floatlite-016-final.exe` 哈希一致）复测翻译路径仍能上屏「你好」。
- 内存（psutil，Shell PID 7080）：刚启动空闲 WS/Private 12.26/2.02 MB；结果卡+EDIT 可见 31.33/10.62；中文上屏后 34.33/10.79（Private +0.17 MB；`TextInputFramework.dll` 加入壳模块表约 +3 MB WS）；Esc 关闭卡片后 34.36/10.79，模块不立即卸载。VM 无搜狗，第三方 IME 加载量未实测，已在 D039 写明按 D027/D038 不在 host 做 GUI 验收及后续重审触发。
- 门禁：完整 `scripts/check.ps1`（非 -Fast）退出 0、`CHECK OK`，277 passed / 0 failed / 6 ignored，含 release 构建；fmt/clippy 通过。
- 收尾：实现完成，待用户人工验收；`CURRENT.md` / 本片状态保持「进行中」，ISSUE-0034 in-progress，验收通过后删 issue、收口并提交 tag `slice-016`。VM 与 host proxy 已停止，VM `floatlite*` 进程 0。
- 收口（2026-12-27）：用户要求提交；`c969b32` 已推送 origin/main，按用户指示收口并打 tag `slice-016`；ISSUE-0034 已解决并删除，`CURRENT.md` 标记「已完成」。搜狗等第三方 IME 加载量未实测（D039 重审触发保留）。

## 2026-12-27 · 017 · 打开历史对话时自动弹出划词助手（ISSUE-0035）

- 问题：用户报告在面板打开历史对话时自动弹出划词助手。VM release 复现：点历史入口后 `FloatLiteSelectionToolbar2` 出现在历史列表上方；日志 `selection: captured chars=2`；UIA FocusedElement 为面板 Document 且 TextPattern 选区非空。
- 根因：`selection/mod.rs::handle_mouse` 对不在划词 UI 内的每个 LeftUp 都 `schedule_capture`；`selection/capture.rs::capture_at` 还会把覆盖点击点的 FocusedElement 当候选——WebView2 Document 覆盖整个面板，其残留选区被当成新划词；壳进程窗口与面板子进程顶层窗口 `FloatLitePanel`（点击实际命中 msedgewebview2 子窗口）未排除。
- 修复：`selection/mod.rs` 在 LeftDown 记录、LeftUp 跳过落在 FloatLite 自身窗口的点击（`WindowFromPoint → GetAncestor(GA_ROOT)` 后按同进程 PID 或 `PANEL_WINDOW_CLASS` 判定；从自身窗口起手拖到外面松手也不捕获）；`panel_child.rs` 导出 `PANEL_WINDOW_CLASS` 常量复用；新增单测 `own_root_windows_cover_shell_pid_and_panel_class_only`。外部应用划词与 UIA 文本读取逻辑不变。
- VM 实测（Win11 VM，2258×1360/96 DPI，release，Microsoft Pinyin，划词 enabled）：修后打开面板点历史入口、点历史对话 + 再 3 轮（每次点历史图标→打开不同会话）均无 `FloatLiteSelection*`、日志只有 HistoryList/HistoryGet、无 `selection: captured`；回归记事本拖选→工具条→翻译结果卡→底部追问 `nihao` 上屏「你好」正常。截图 `docs/shots/017-vm-before-history-toolbar.png`、`017-vm-after-history-list.png`、`017-vm-after-history-conversation.png`。
- 门禁：第一次完整 `scripts/check.ps1` 因已知偶发 `ai::http::tests::maps_connection_failure`（WinHTTP Timeout 12002）失败（277 passed / 1 failed / 6 ignored）；单跑通过；第二次完整 `scripts/check.ps1` 退出 0、`CHECK OK`（278 passed / 0 failed / 6 ignored，含 release 构建）。
- 状态：实现与 VM 实测完成，待用户人工验收；`CURRENT.md` / ISSUE-0035 保持进行中，验收通过后删除 issue、收口并打 tag `slice-017`。VM/proxy 已停止，VM `floatlite*` 进程 0。
- 收口（2026-12-27）：用户确认验收；实现提交 `318021c` 已推送 origin/main，按验收收口并打 tag `slice-017`；删除 ISSUE-0035，`CURRENT.md` 标记「已完成」。

## 2026-12-27 · 018 · Home quick action 「翻译一下」 (implemented, pending manual verification)

- Request: user asked for an interactive button on the home page labeled 「翻译一下」; clicking it should put `翻译一下：` into the input box.
- Change: `frontend/src/components/ChatView.vue` adds a `.chip.empty-chip` button in the empty-home hero, `TRANSLATE_PROMPT = '翻译一下：'`, and `insertTranslatePrompt()`. It prepends the phrase to an existing draft (does not duplicate if already present), focuses the textarea at the end, never sends, and is disabled while the composer is busy. No Rust/IPC/history changes for 018.
- Follow-up: user confirmed the prefix behavior is preferred.
- Verification: `pnpm --dir frontend build` passed; full `scripts/check.ps1` → `CHECK OK` (284 passed / 6 ignored). VM release (Win11, 2258×1360/96 DPI, build `floatlite-018-019.exe`): home shows button; click → `翻译一下：`; existing `existing draft` → `翻译一下：existing draft`; second click unchanged; screenshot `docs/shots/019-vm-home-button.png`, `docs/shots/019-vm-typed-draft.png`.
- Status: awaiting user manual verification; not committed/tagged.

## 2026-12-29 · 019 · Unsent composer draft lost on close/reopen (ISSUE-0037; implemented, VM verified, pending manual verification)

- Problem: user reported typed-but-unsent text disappears after closing and reopening the floating window.
- Root cause: `state.draft` was only in the Vue page memory. Closing hides the panel; after the idle timeout (default 180 s) the shell destroys the child, so reopening creates a fresh page with an empty draft. App restart has the same effect.
- Fix: new `src/ai/draft.rs` stores the draft atomically at `%LOCALAPPDATA%\FloatLite\draft.json` with strict `{version,text}` validation (up to 200k chars, no NUL; corrupt files load empty; no content logging). `AiService` loads the draft at startup, handles `AiRequest::DraftSet`, includes `draft` in `AiEvent::Sync`. Frontend `state.draft` watcher sends `draft_set` on every change (typing, 「翻译一下」 insertion, send/new-chat clears, error restore); the first sync hydrates an empty composer from `sync.draft` and later syncs never overwrite local typing. Debug output shows only `text_chars`.
- Unit tests: `ai::draft` (4), `draft_requests_and_sync_enforce_the_prompt_limit`, `draft_survives_service_restart_until_cleared`, `events_round_trip`, `requests_round_trip`, debug-redaction tests; full gate `scripts/check.ps1` → `CHECK OK`, 284 passed / 6 ignored, release build OK (2026-12-29).
- VM evidence (Win11, 2258×1360/96 DPI, `floatlite-018-019.exe --panel-idle-seconds 4 --log-file C:\FloatLiteTest\fl019.log`): typed `翻译一下： unsent draft 2026`; titlebar X → log `panel: closed (panel), idle timeout=4s` → `panel: destroying child pid=4384 (idle timeout)` → `panel: exiting`, only shell left; hotkey reopen → UIA input value restored exactly and focused (`docs/shots/019-vm-reopened-draft.png`). Forced shell kill + relaunch → `翻译一下： keep once` restored (`docs/shots/019-vm-restart-draft.png`). New chat → `Ai(NewChat)` + `Ai(DraftSet { text_chars: 0 })`, disk `{"text":"","version":1}`. Log audit: 0 hits for test draft text in both run logs; only char counts logged.
- Cleanup: VM test app stopped; test `draft.json` removed (it did not exist before). Host copies of VM logs at `D:\VMs\Win11-FloatLite\fl019-run1.log`, `fl019-run2.log` (outside repo).
- Not separately exercised: a real network send to clear the draft (same `state.draft = ''` watcher path as the VM-verified New chat clear) and UI typing at the 200k-character limit (Rust tests cover the boundary).
- Status: awaiting user manual verification; not committed/tagged. `CURRENT.md` points to 019; 018 also still awaiting manual verification.

## 2026-12-30 · 018/019 closeout

- User completed hands-on verification on the main computer and confirmed everything passes.
- Closed slice 018 (home 「翻译一下」 button) and slice 019 (persistent unsent draft); deleted resolved ISSUE-0037 per ledger rule; `CURRENT.md` marked completed; README/AGENTS/SLICES index updated.
- Committed and pushed `origin/main`; tags `slice-018` and `slice-019` point at the closeout commit.
