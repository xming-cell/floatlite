# FloatLite

低内存的 Windows 桌面常驻悬浮窗。核心取舍：**常驻的只有 Rust 原生壳**（托盘、悬浮球、全局热键、窗口管理），**界面（WebView2 + Vue）按需创建、关闭即销毁**；不常驻 Electron/Python/Node 运行时。

当前状态：切片 001（骨架）、002（界面视觉设计）、003（面板架构重构与启动/内存优化）、**004（AI 对话）**、**005（图片附件与截图提问）**、**006a（全系统划词）**、**006b（划词追问）**、**006c（划词助手返工）**、**006d（朗读与换声音）** 与 **007a（上下文轻量显示）** 与 **007b（联网搜索与引用）** 与 **008（对话视觉重做）** 已完成，tag `slice-001` / `slice-002` / `slice-003` / `slice-004` / `slice-005` / `slice-006a` / `slice-006b` / `slice-006c` / `slice-006d` / `slice-007a` / `slice-007b` / `slice-007b-fix` / `slice-008`。003 把 WebView2 面板迁出常驻壳，改由同 exe 的 `--panel` 子进程承载：热键/点击先显示原生 GDI 快窗（加载 / 失败兜底），再异步接续面板；隐藏时挂起保活，默认 180 s 空闲后彻底销毁子进程；并补齐单实例、启动超时与失败重试/查看日志/退出。2026-12-18 完成 004 前置 ISSUE-0005（页面就绪握手）/ 0006（位置记忆）/ 0007（可缩放与几何持久化，D018），随后完成 **004 AI 对话**：Rust 壳内 OpenAI 兼容流式引擎（WinHTTP + SSE）、Windows 凭据管理器密钥、每会话 JSON 历史与本地搜索、对话 / 历史 / AI 配置三屏、Markdown 安全渲染、停止 / 错误重试 / 重新生成、隐藏或空闲销毁面板后继续生成；密钥不进配置 / 历史 / 日志（Debug 脱敏），仅 AI 配置页经 Rust 取回用于掩码 / 显隐 / 复制（D017）。Q3 第 3 问（配置屏字段）2026-12-18 已确认按默认字段（无官网链接、保留模型，D022）；生成完成且空闲销毁后重开恢复最近完成会话，「新建」后重开保持空态；AI 配置页可按接口地址手动获取模型列表并单选搜索回填（D023）；用户 2026-12-18 手测真实第三方 OpenAI 兼容服务正常。2026-12-18 完成 **005 图片附件与截图提问**：输入框「+」三项菜单（上传图片 / 截图提问 / 共享屏幕）；GDI BitBlt 抓屏与 8 把手选区（复制 / 取消 / 确认、Enter / Esc）；待发单图与默认「解释图片 →」；图片附件入历史（JSON image 元数据 + 每会话图片目录）、追问 / 重新生成带 image_url、对话内手动保存图片、删除 / 清空一并清图；读图失败明确报错；悬浮球改为双气泡（D024）；上传 / 保存对话框在 `--panel` 子进程。2026-12-18 005 收尾（ISSUE-0014/0015/0016 已解决）：选区初始手动框选、覆盖窗双缓冲消闪、共享屏幕点击→附件 651 → 329–377 ms（85 tests / `CHECK OK`，证据 `docs/shots/005-wrap-*`；2026-12-18 回归修复缩放预览源 Y 偏移，86 tests / `CHECK OK`，证据 `docs/shots/005-preview-fixed-*`）。旧 005 的 OCR / 一次性翻译 / 截图动作条 / 本地 ASR / 本地 LLM worker 移入 ISSUE-0012/0013（deferred）。2026-12-18 完成 **006a 全系统划词**（tag `slice-006a`，D026）：悬浮球/托盘右键菜单可勾选「划词助手」（默认关闭，`selection.json` 持久化）；仅用 UI Automation 读取选区（不读剪贴板）；选区上方 8 逻辑 px 的无焦点原生工具条（AI 搜索 / 翻译 / 总结 / 复制），单次动作做一次性流式请求（当前主模型、不接搜索 API、不写会话历史、不进面板）；长选区 >8000 字只提示不发送，未配置可「去配置」；文本只留内存、不写日志；103 tests / `CHECK OK`，release 证据 `docs/shots/006a-*.png`。2026-12-19 完成 **006b 划词追问**（tag `slice-006b`，D028）：工具条增加「追问」，原生无焦点卡片（引用选区 + 多行输入 + Ctrl+Enter 发送），发送后进入面板新建 `origin=selection_ask` 会话并写历史（标题「追问：…」、用户消息 `选中的这段“<选区>”，<问题>`），可继续多轮/重开恢复；历史列表与标题栏显示「划词追问」；未配置先落 AI 配置页；生成中提示先停止不排队；单次动作仍不入历史；选区/问题不读剪贴板、日志无文本；108 tests / `CHECK OK`，VM release 证据 `docs/shots/006b-*.png`。2026-12-21 完成 **006c 划词助手返工**（tag `slice-006c`，D030）：工具条改为 4 按钮 `AI 搜索 / 翻译 / 总结 + 分隔条 + 复制`（移除「追问」与 `FloatLiteSelectionAsk` 追问卡）；单张 420 宽结果卡（词典/句段翻译、总结要点 + 结论、AI 搜索轻排版、骨架 + 正在思考计时 + ≥8s 提示、流式停止、失败重试、未配置去配置、复制/重转/关闭）；严格/智能上下文 chip 与 `selection.json` 的 `context_mode`；翻译目标语言四选与默认映射；底部 composer 追问发送后沿用首次回答进面板新建 `origin=selection_ask` 会话并写历史（标题「划词追问：…」）；计时日志与 `enable_thinking:false` 回退缓存；面板启动超时 10 s → 30 s（应对慢机/WebView2 冷启动，D030）；133 tests / `CHECK OK`，VM release 证据 `docs/shots/006c-*.png`。2026-12-21 完成 **006d 朗读与换声音**（tag `slice-006d`，D029）：工具条第 5 按钮「朗读」（朗读中同位置等宽「停止」，右键声音菜单）、结果卡 header 喇叭与词典词头/音标/译文喇叭共用朗读会话；Rust 按需调用 Windows SAPI 桌面 + OneCore 声音（读完/停止释放、无常驻 COM/线程/进程），`mostly_chinese` 自动选中文/英文声音，手动选声写 `selection.json` `voice_id` 重启保持，声音缺失回退自动并轻提示；不联网、不写历史、日志只记 voice id / 时长；143 tests / `CHECK OK`，VM 有声实测证据 `docs/shots/006d-*.png`。剪贴板兼容模式、窗口固定记 ISSUE-0019/0020（deferred）；ISSUE-0021 中 006a/006b 工具条、结果窗、追问卡部分已由 006c 重做，005 框选覆盖层与快窗视觉仍 deferred。打开面板仍以 WebView2 为主，D019 复评保留方案（ISSUE-0001 open）。后续 009 = 对话图片预览与复制/另存、010 = 划词工具条收起与结果卡固定/关闭、011 = 搜索智能化 + 检索状态行 + 行内来源；原 008 工具调用最小集顺延为 012；不内置免费模型插件，不做终端/PowerShell/代码执行等（D020）。视觉基线（默认主题瓷白松石）见 `frontend/design/README.md`；2026-12-18 已修复 ISSUE-0003/0004：exe 文件图标（RT_ICON，9 档）由 `build.rs` 调用 Windows SDK `rc.exe` 嵌入，悬浮球按 002 稿落为松石绿气泡（64 逻辑像素，悬停 / 按下 / 拖动 / 打开五态；005 起为双气泡，D024）。

2026-12-23 完成 **008 对话视觉重做**（tag `slice-008`，用户五项体验改进第 1 项）：用户消息右对齐气泡、去掉「你」并用更明显的松石浅底；AI 回复无气泡、背景跟随面板画布（不纯白）、去掉每轮标头；正文 15px / 行高 1.7，标题 / 加粗 / 列表 / 代码块 / 表格向豆包看齐；操作行悬停或键盘 `focus-within` 显示，时间移入操作行。完整 `check.ps1` → `CHECK OK`（173 tests / release 28.19s）；视觉证据 `docs/shots/008-*.png`；因 VM 未运行，本片在 host 实测，详见 `SPEC.md` 与 `LOG.md`。

## 技术栈

| 层 | 选择 |
|----|------|
| 常驻壳 | Rust + Win32（`windows` 0.101），无控制台，单 exe |
| 悬浮球 | Win32 分层窗口 + `UpdateLayeredWindow` 自绘（无控件库） |
| 面板 | 同 exe `--panel` 子进程：`wry` 0.58.2 + WebView2，独立窗口（20px 圆角）；隐藏 `TrySuspend` + `EmptyWorkingSet`，默认空闲 180 s 后子进程销毁 |
| 前端 | Vue 3 + Vite 8 + TypeScript 6，`vite-plugin-singlefile` 打成单个 HTML，`include_str!` 嵌进 exe |
| 桥接 | 壳 ↔ 子进程：stdin/stdout 行 JSON 协议（`prepare/show/hide/quit` ↔ `ready/shown/close_requested/failed/geometry`，另有 AI 命令 / 状态事件）；前端 `window.ipc.postMessage(JSON)` → 面板子进程 `cmd` 白名单（`close/ping/drag/ready/resize` 及对话、历史、配置、密钥命令）→ 子进程事件循环（`close` 以 `close_requested`、移动 / 缩放以 `geometry` 通知壳；AI 请求转交壳内引擎） |
| 门禁 | `scripts/check.ps1`（前端 install/typecheck/build + cargo fmt/clippy/test/release，支持 `-SkipInstall/-FrontendOnly/-RustOnly/-Fast`）；`scripts/latency.ps1` 量化热键→面板可见延迟 |

更完整的选型理由与决策见 `docs/decision-log.md`。

## 环境

- Windows 10/11 x64；**WebView2 Runtime**（本机 159.0.4402.55，系统自带更新）
- Rust stable（本机 cargo/rustc 1.100.1，`cargo` 在 `%USERPROFILE%\.cargo\bin`，脚本已自动加 PATH）
- Windows SDK `rc.exe`（`build.rs` 用来把 `assets/icon.ico` 编成 exe 资源；会从 PATH、`WindowsSdkDir` 与 `Program Files (x86)\Windows Kits\10\bin\<最新版本>\x64\rc.exe` 自动查找）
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

- **悬浮球**：主屏右下角，64 逻辑像素松石绿双气泡（002 瓷白松石稿；005 起改版双气泡，D024）；悬停上浮并加深投影、按下缩小变暗、拖动跟手且略放大、面板打开时显示松石光圈；左键按住可拖动（阈值 3 px，不误触开关）；左键单击开/关面板；右键菜单（打开面板 / 划词助手（可勾选，默认关闭） / 退出 FloatLite）。
- **全局热键**：`Ctrl+Shift+Space` 开/关面板。
- **快窗与面板**：热键 / 点击后先显示原生快窗（QW-1 加载 / QW-3 失败兜底），WebView2 就绪后接续面板；默认 420×600 逻辑像素，可拖四边 / 四角缩放（最小 360×480、最大当前工作区），20px 圆角；移动 / 缩放后的位置与尺寸保存在 `%LOCALAPPDATA%\FloatLite\panel.json`，关闭重开与重启后恢复，越界夹回工作区；首次默认贴着悬浮球；标题栏可拖动；X / Esc 关闭。
- **关闭与销毁**：关闭面板后子进程隐藏并挂起（`TrySuspend` + 修剪工作集），默认 180 s（`--panel-idle-seconds`，0..=3600）内重开直接复用；超时或退出时彻底销毁子进程及全部 `msedgewebview2`。WebView2 失败/启动超过 30 s 时快窗显示错误态，可重试、查看日志或退出。
- **单实例**：再次启动只唤醒已有实例打开面板并退出（不新增悬浮球/第二个热键占用）。
- **托盘**：左键切换面板，右键菜单（打开面板 / 划词助手（可勾选，默认关闭） / 退出 FloatLite；Win11 可能默认收在溢出区）。
- **划词助手**：在悬浮球/托盘右键菜单勾选开启（默认关闭，状态写入 `%LOCALAPPDATA%\FloatLite\selection.json`）；开启后在任意应用选中文本、松开鼠标，选区上方 8 逻辑 px 出现无焦点原生工具条 `AI 搜索 / 翻译 / 总结 + 分隔条 + 复制 / 朗读`，Esc 或点击外部收起；一次动作打开 420 逻辑 px 宽的原生结果卡（最大高 560，圆角 18）：翻译有语言行与词典 / 句段两种版式，总结给 3–5 条要点 + 结论，AI 搜索做轻排版并标注未联网；chip 切换严格 / 智能上下文（`selection.json` 的 `context_mode`，默认 smart，取不到上下文回退严格）；生成中显示骨架、正在思考计时与已用时，≥8 秒提示可停止 / 重试；失败可重试，未配置可直接去 AI 配置页；复制结果 / 重新生成 / 关闭在卡片 header，复制工具条按钮写剪贴板并显示「已复制到剪贴板」1.5 秒；选区 >8000 字只提示不发送；卡片底部输入追问（1–2000 字，Enter 发送，生成中禁用），发送后关闭卡片，面板新建 `origin=selection_ask` 会话：首次动作提示词 + 首次回答（不重生成）+ 追问继续流式，标题「划词追问：<问题前 20 字>」，历史列表与标题栏显示「划词追问」，可继续多轮 / 重开恢复；面板生成中不打断不排队，卡片保留输入并提示先停止。工具条末尾「朗读」用当前/自动声音读选区，朗读中同位置变「停止」，右键打开声音菜单（自动选择 + 系统声音枚举，手动选择持久化 `selection.json` `voice_id`）；结果卡 header 喇叭读结果正文，词典卡词头 / 音标行 / 译文各一个小喇叭（词头读原文、音标强制英文自动、译文只读释义），一次只读一段，新朗读停旧的；所选声音不可用回退自动并轻提示，无系统声音提示不可用；停止触发含再点停止 / Esc / 关闭卡片 / 外部点击 / 选区变化 / 新动作 / 新朗读 / 退出。单次动作（AI 搜索 / 翻译 / 总结 / 复制 / 朗读）不写历史、不进面板；选区 / 上下文 / 问题 / 结果只留内存，不读剪贴板，日志只记长度与耗时。详见 `frontend/design/screens/selection-v2.html`、`SPEC.md`、D026 / D028 / D029 / D030。

## 视觉基线（002）

默认主题为 **瓷白松石（组件 02 + 配色 02）**：420×600 逻辑像素，浅色画布、松石绿主色、衬线标题。入口为 `frontend/design/index.html`（`pnpm --dir frontend dev` 后访问 `/design/index.html` 或直接打开文件），选型、tokens、界面/状态/原生层规范见 `frontend/design/README.md`。

003 已按 002 稿落地面板空态与原生快窗（QW-1/QW-2/QW-3）；2026-12-18 已按 002 稿落地悬浮球视觉（`idle/hover/pressed/dragging/open` 五态、64 逻辑像素、48 逻辑像素透明阴影边距）。
托盘与窗口图标在 2026-12-17 图标修订中更新为 `assets/icon.ico`（`include_bytes!`）；exe 文件本身的图标资源（RT_ICON）已于 2026-12-18 由 `build.rs` 调 `rc.exe` 嵌入 9 档图标（见 ISSUE-0003 / D021）。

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

## 测试环境（默认虚拟机，D027）

除非用户明确要求“在主机测试”，真机 / 交互 / 发布验收默认在 Windows 11 虚拟机中做（详细步骤见 `DEV.md` §7）。

- 虚拟机：`D:\VMs\Win11-FloatLite\Win11-FloatLite.vmx`（VMware Workstation，`Win11-FloatLite`，4 GB / 4 vCPU，host-only VMnet1）；guest `WIN11-FLT\tester`（管理员），当前主用地址 `169.254.156.220`（VMnet1 自动地址，可能漂移；测试前先 `vmctl.ps1 health`），屏幕 2258×1360 / 96 DPI。
- 桌面桥接：guest 的 `FloatLite-WindowsMCP` 计划任务提供 Windows-MCP HTTP `http://169.254.156.220:8000/mcp`，DSH profile 的 `windows-vm-mcp` 连接它；操作工具为 `mcp__windows_vm__*`。
- 出网：guest 无直连外网，主机运行 `D:\VMs\Win11-FloatLite\vm-proxy.py`（`0.0.0.0:8888`，`ALLOWED` 含当前 guest 地址与历史地址）；guest 的 WinINet 与 WinHTTP 代理指向主机 VMnet1 地址 `169.254.156.119:8888`（不是主机 WLAN 地址）。2026-12-19 / 12-22 已验证发布 exe 的 AI 搜索经 WinHTTP 自动代理流式返回。
- 下发与隔离：主机 `python -m http.server 8123 --directory target\release` 供 guest 下载 `floatlite.exe` 到 `C:\FloatLiteTest\floatlite.exe`；测试数据在 guest 的 `%LOCALAPPDATA%\FloatLite`（真实 AI 配置 + 凭据按 D025）。helper：`D:\VMs\Win11-FloatLite\serve-env.ps1`（密钥不打印、不落仓库 / 日志）。
- 主机历史验收数据保留在下方“实测数据”中；新验收请注明环境（VM / 分辨率 / DPI）。

## 实测数据（按环境标注；006b 起为 Windows 11 虚拟机，006a 及更早为主机历史记录）

### 007a（2026-12-22，release，Windows 11 VM 2258×1360@96 DPI，guest 隔离数据目录 `C:\FLTest\007a\data`，同轮门禁构建的 release；mock 服务只监听 127.0.0.1:18771）
- 内存：本片未改进程模型、未单独实测内存。
- 功能验收：配置页 `上下文上限（TOKENS，可选）` 芯片 `8K / 32K / 64K / 128K / 清除`；点 `32K` → `32768` → 保存写入 `config.json`，重启仍为 `32768`；点 `清除` → 保存移除字段，重启为空（`docs/shots/007a-config.png`、`007a-config-clear.png`）。首轮/后续请求带 `stream_options.include_usage`；mock 对 `/reject-usage/v1` 首次返回 HTTP 400（`Unknown parameter: 'stream_options'`）后客户端去掉字段重试成功并缓存，之后请求不再带（`[true, false, false]`），日志记录回退。服务端 `prompt_tokens=1234` → 状态栏 `上下文 ≈15%`（有本地估算的回复尾）；浮层展示 4 项明细 + 「服务端实测（上次请求）1,234」+ 输入草稿 + 汇总；无上限时状态栏 `≈ 1.3K tokens`、无进度条；mock `6200/7600` → 76% 黄 / 93% 红，浮层 70% 提示 + 「新建会话」（点击回空态）；400 `maximum context length` → 「上下文已满，请新建会话继续」+「新会话」；Esc / 点外部关闭浮层、「设置上限」进配置页（`007a-popover.png`、`007a-popover-esc.png`、`007a-popover-outside.png`、`007a-no-limit.png`、`007a-warn.png`、`007a-newchat.png`、`007a-danger.png`、`007a-full.png`、`007a-config-link.png`）。
- 隐私与门禁：全量 guest 日志 8524 字节检索消息正文关键词 0 命中；完整 `scripts/check.ps1` → **149 tests passed** / `CHECK OK`；release 证据 `docs/shots/007a-*.png` 与 `SPEC.md` 验收记录。

### 006d（2026-12-21，release，Windows 11 VM 2258×1360@96 DPI，HDAudio 声卡，guest `%LOCALAPPDATA%\FloatLite`；卡片场景用 guest 本地 mock，测后恢复真实配置）
- 内存（仅 floatlite 与其 msedgewebview2 子进程树）：空闲壳 1 进程 WS 11.79 / Private 1.96 MB；朗读中 36.15 / 7.28 MB；停止后 26.64 / 6.18 MB；`processes=1 webview2=0`，无 SAPI 常驻进程。
- 功能验收：工具条 5 按钮 + 分隔条 + 复制、朗读中同位置「停止」+ 方块；自动英文 Zira `done duration_ms=4435`、自动中文 Huihui `start 14:25:26.505`、手动 Huihui → 停止 `duration_ms=3135`；结果卡 header 喇叭读正文并变停止、词典词头/音标/译文各一喇叭（音标强制英文 Zira `done 1505 ms`）、句段卡仅 header；新朗读停旧 `stop 13608` → `start`；右键声音菜单 4 个声音（Huihui / Zira / Kangkang / Yaoyao）+ 自动选择推荐 + footer，结果卡右键菜单在卡片下方；选中 Huihui 写 `selection.json` `voice_id`、重启（14:05:01）后保持，切自动写 `voice_id:null`；注入无效 `TTS_MS_XX-GONE_11.0` 回退自动 `mode=fallback` 并轻提示（工具条 toast / 卡片底部提示行），无效 id 未改坏；关闭卡片 `stop 986 ms`、Esc/选区变化 `stop 975/1909 ms`、退出 `stop 1306 ms` 后 `shell: shutdown complete`；日志检索选区/结果关键词 0 命中、history 无新增。
- 门禁：完整 `scripts/check.ps1` → **143 tests passed** / `CHECK OK`（release 27.20 s）；证据 `docs/shots/006d-*.png` 与 `SPEC.md` 验收记录。

### 006c（2026-12-21，release，Windows 11 VM 2258×1360@96 DPI，guest `%LOCALAPPDATA%\FloatLite`，真实配置 + Windows 凭据）
- 内存（仅 floatlite 与其 msedgewebview2 子进程树）：空闲壳 1 进程 WS 11.15 / Private 1.68 MB；划词工具条（UIA 已加载）19.78 / 3.19 MB；结果卡打开 25.80 / 4.16 MB；打开面板 8 进程 323.24 / 94.55 MB（面板子进程 + WebView2 的 VM 数据）。
- 功能验收：工具条 4 按钮 + 分隔条 + 复制、toast 1.5 s；翻译词典（allocate，26px 词头 / 英美妙音标 / 词性 / 释义 / 搭配 / 例句）、中→English 默认、语言菜单切日本語重译、句段译文；总结 3–5 要点 + 结论；AI 搜索轻排版 + 未联网标注；strict ↔ smart chip 切换立即重跑并持久化 `selection.json`；骨架 + 正在思考 + 已用时、8.7 s 提示、流式停止、失败重试、未配置去配置；底部追问 → 新建 `origin=selection_ask` 历史（首次提示 + 首次回答沿用 + 追问回答，标题「划词追问：…」，4 条消息）→ 面板继续多轮（6 条消息）→ 隐藏重开恢复；单次动作不写历史；剪贴板哨兵不变、日志无选区/问题/正文；面板忙时卡片保留输入并提示、不新建会话；>8000 字只提示；Esc/外部点击关闭、不抢焦点（前台仍 Notepad）。
- 门禁：完整 `scripts/check.ps1` → **133 tests passed** / `CHECK OK`（release 44.45 s）；证据 `docs/shots/006c-*.png` 与 `SPEC.md` 验收记录。

### 006b（2026-12-19，release，Windows 11 VM 2258×1360@96 DPI，guest `%LOCALAPPDATA%\FloatLite`，真实配置 + Windows 凭据）

- 内存（仅 floatlite 与 `--webview-exe-name=floatlite` 的 msedgewebview2）：空闲壳 1 进程 WS 12.09 / Private 1.90 MB；划词工具条 20.55 / 2.95 MB；追问卡打开 20.88 / 2.87 MB；打开面板（7 进程）323.57 / 95.62 MB（面板子进程 + WebView2 的 VM 数据，不直接对比主机历史）。
- 功能验收：记事本拖选 → 5 按钮工具条（AI 搜索 / 翻译 / 总结 / 追问 / 复制）；「追问」卡不抢焦点（前台仍 Notepad）；输入「这句话是什么意思？」Ctrl+Enter 发送 → 面板流式回答；历史 `origin=selection_ask`、标题「追问：这句话是什么意思？」、用户消息 `选中的这段“<选区>”，<问题>`；继续追问「请再简短一点」得多轮（`messages=4`）；历史徽标「划词追问」与标题栏来源；隐藏/显示面板恢复会话；单次「AI 搜索」不入历史；剪贴板哨兵 `SENTINEL-006B-DO-NOT-TOUCH` 发送前后不变；未配置落 AI 配置页且无 history；生成中发送仅 `selection: ask dispatched`、无 `Ai(Ask)`、不新建会话；日志无选区/问题/结果文本。
- 门禁：完整 `scripts/check.ps1` → **108 tests passed** / `CHECK OK`；证据 `docs/shots/006b-*.png` 与 `SPEC.md` 验收记录。

### 006a（2026-12-18，主机 2560×1600@144 DPI，release，隔离实例 `%TEMP%\FloatLite-test-006a`，真实配置 + Windows 凭据）

- 空闲壳（启用划词、无面板）：1 进程、`webview2=0`，WorkingSet **21.59 MB** / PrivateBytes **3.07 MB**；005 空闲为 11.53 / 1.71 MB，升高归因于 UIAutomation 与钩子/选区模块加载（观察项）。
- 划词工具条显示：WorkingSet 21.61 MB / PrivateBytes 3.09 MB；结果卡打开：27.79 / 4.30 MB（另一次 27.29 / 4.63 MB）。
- 功能验收：记事本（`RichEditD2DPT`）与 Edge（Chromium）UIA 选区捕获成功，选区前后剪贴板保持哨兵不变；选区上方 8 逻辑 px；点击不抢焦点；Esc/外部点击收起；AI 搜索 / 翻译 / 总结真实流式；错误重试、未配置去配置、复制 1.5 s 恢复、9000 字只提示均实测；日志无选区文本、无 `history`。
- 门禁：完整 `scripts/check.ps1` → **103 tests passed** / `CHECK OK`；证据 `docs/shots/006a-*.png` 与 `SPEC.md` 验收记录。

### 003（2026-12-17，release）

- 空闲壳：1 进程、WorkingSet 10.89 MB / PrivateBytes 1.64 MB、`webview2=0`。
- 热键 → 快窗可见（`latency.ps1`，目标 ≤150 ms）：`-Direct` 9 次中位 **2.5 ms**（首帧 30.1 ms，p90 30.1 ms）；热键模式 5 次中位 **12.6 ms**（首帧 23.1 ms，p90 23.1 ms）。
- 冷打开接续：子进程 spawn → initialized 372 ms → webview ready 426 ms → child ready → shown 16 ms，全程约 0.45 s。
- 打开面板：7 进程（壳 + 子进程 + 6 个 `msedgewebview2`），WorkingSet 399.96 MB / PrivateBytes 192.82 MB（子进程仅 20.99 MB / 3.2 MB）。
- 关闭挂起：WorkingSet 334.77 MB / PrivateBytes 190.67 MB（只修剪工作集，Private 不回落）；热重开 376.3 MB / 202.82 MB。
- 空闲超时销毁（`--panel-idle-seconds 2`）：隐藏约 3.5 s 后仅剩壳 1 进程、WorkingSet 12.46 MB / PrivateBytes 2.04 MB、`webview2=0`，壳存活。
- 单实例、WebView2 失败兜底、真实鼠标点击重试/退出、空闲销毁均有日志与截图证据（`docs/shots/003-*.png`、`LOG.md`、`SPEC.md` 验收记录）。

### 001（对照）

- 首次空闲（未开面板）：WorkingSet 11.26 MB / PrivateBytes 1.66 MB / 私有工作集 1.2 MB，`webview2=0`。
- 打开面板：7 个进程（floatlite + 6 个 msedgewebview2），私有工作集合计 **114.28 MB**，PrivateBytes 合计 188–221 MB，WorkingSet 合计 388–408 MB。
- 关闭面板（X / Esc / 热键）：`webview2=0`；5 次开合后 WorkingSet 3.41–3.54 MB、私有工作集 1.15–1.51 MB（稳定无增长）；宿主 PrivateBytes 仍约 36 MB。
- 热键 → 面板可见：1.3–2.0 s（4 次）。
- 2026-12-16 复测热键 → 面板可见：997.6 / 1217.5 / 1248.1 / 1183.7 / 1126.7 ms（中位数 1183.7 ms）；`-Direct` 模式 1886.3 / 1832.4 ms。仍超 150 ms 预算。

**已知缺口 / 遗留**：2026-12-18 已修复并删除 ISSUE-0005（面板卡加载）/ 0006（位置记忆）/ 0007（可缩放，最小 360×480 逻辑、最大工作区），记录见 `LOG.md` 与 D018。004 已完成 AI 对话核心闭环（74 个单测，`CHECK OK`），实机以本地 mock SSE 验收；用户 2026-12-18 手测真实第三方 OpenAI 兼容服务正常。Q3 第 3 问（配置屏字段）已确认按默认字段（D022）；生成完成且面板空闲销毁后重开已恢复最近完成会话，「新建」后重开保持空态；AI 配置页已支持手动获取模型列表并单选搜索回填（D023，证据 `docs/shots/0010-model-*`、`0009-*`）。**005 已完成图片附件与截图提问**（含 2026-12-18 收尾：手动框选、双缓冲、共享屏幕提速；回归修复选区缩放预览源 Y 偏移；86 个单测，`CHECK OK`；真机 release 证据 `docs/shots/005-*.png`、`005-wrap-*`、`005-preview-fixed-*`），实测空闲壳 WS 11.53 / Private 1.71 MB、面板全量 8 进程 WS 483.89 / Private 238.42 MB、共享屏幕截图后 WS 422.92 / Private 251.74 MB；旧 005 的 OCR / 一次性翻译 / 截图动作条与本地 ASR / LLM worker 转 ISSUE-0012/0013（deferred）。D020（2026-12-18）记录方向确认与后续排期，新增 ISSUE-0011（通用符号计算按需 worker 未决，deferred）。003 已解决启动延迟（快窗 ≤150 ms，实测中位 2.5–12.6 ms）、关闭后宿主私有提交残留（WebView2 已移出壳）与单实例；但面板打开期间内存仍以 WebView2 为主（004 实测全量 8 进程 WS 391.99–402.83 MB / Private 152.69–173.69 MB），未达到 ≤80 MB 的初始预算。D019 复评保留 WebView2 面板子进程方案（空闲超时彻底销毁），暂不切纯 Rust 原生 UI。挂起只修剪工作集、Private 不回落，用户 2026-12-18 确认接受现状（D022，ISSUE-0002 关闭）。2026-12-18 已修复 ISSUE-0003（exe 文件图标 RT_ICON）与 ISSUE-0004（悬浮球 002 视觉）并删除对应问题文件（证据见 `docs/shots/issue-0003-*`、`issue-0004-*` 与 `LOG.md`）；多显示器、托盘溢出引导未做；桌面快捷方式仍无，005 未新建。**006a 已完成**（103 个单测，`CHECK OK`，release 证据 `docs/shots/006a-*.png`）：启用划词后空闲内存升至 WS 21.59 / Private 3.07 MB（UIAutomation / 钩子加载，观察项）；仅实测记事本/Edge UIA，Office / VS Code / 终端等未测（ISSUE-0019 deferred）；TTS 已由 006d 完成，窗口固定、视觉打磨 deferred（ISSUE-0020/0021）。**006b 已完成**（108 个单测，`CHECK OK`，VM release 证据 `docs/shots/006b-*.png`）：追问卡片、进面板写 `origin=selection_ask` 会话、多轮/重开恢复、历史徽标、未配置落配置页、生成中不排队、剪贴板哨兵与日志无文本均实测；VM 内存空闲 12.09/1.90 MB、工具条 20.55/2.95、追问卡 20.88/2.87、面板 7 进程 323.57/95.62 MB。**006c 已完成**（133 个单测，`CHECK OK`，VM release 证据 `docs/shots/006c-*.png`）：划词工具条 / 结果卡 v2、翻译词典与目标语言、总结 / AI 搜索轻排版、严格 / 智能上下文、底部追问交接进面板、多轮与重开恢复、未配置 / 失败 / 面板忙、隐私与剪贴板哨兵、内存 11.15/1.68（空闲）、19.78/3.19（工具条）、25.80/4.16（结果卡）、323.24/94.55 MB（面板 8 进程）均实测；面板启动超时 10 s → 30 s（D030）。**006d 已完成**（143 个单测，`CHECK OK`，VM release 证据 `docs/shots/006d-*.png`）：朗读按钮 / 声音菜单 / 结果卡与词典喇叭 / 自动与手动选声重启保持 / `voice_id` 无效回退提示 / 停止触发 / 隐私与无残留均实测；内存空闲 11.79/1.96、朗读中 36.15/7.28、停止后 26.64/6.18 MB；无系统声音空列表用单测覆盖。

**007a 已完成**（2026-12-22，tag `slice-007a`，149 个单测，`CHECK OK`，VM release 证据 `docs/shots/007a-*.png`）：配置页上下文上限（8K/32K/64K/128K/清除、重启保持/清除）、`stream_options.include_usage` 与 400 回退缓存、状态栏 `上下文 N%` / 无上限 `≈ N tokens`、明细浮层（4 项 + 服务端实测 + 输入草稿）、≥70% 黄 / ≥90% 红提示与「新建会话」、超长错误「上下文已满，请新建会话继续」+「新会话」、日志无正文；本片仅 UI/usage 状态，未改常驻进程模型、未另测内存。下一片 007b（联网搜索与引用）待开。

## 文档怎么读

`docs/FILEMAP.md`（唯一文件地图 / 链路 / 排障路由）→ `AGENTS.md`（规则与命令）→ `SLICES.md`（切片队列）→ `SPEC.md`（当前切片）→ 本文件余下各节（概览 / 实测）；需要时再查 `LOG.md`（历史）、`TROUBLESHOOTING.md`（坑）、`docs/decision-log.md`（不可逆决策）。`DEV.md` 是本地 dev 模式速查，`frontend/design/README.md` 是 002 视觉基线。

## 目录

文件级地图（每文件职责、端到端链路、症状 → 文件排障）见 `docs/FILEMAP.md`（唯一来源）。顶层：

```text
floatlite/
├── src/        常驻壳（Rust + Win32）
├── frontend/   Vue 3 + Vite 面板（单 HTML 产物）
├── assets/     图标
├── scripts/    门禁与实测脚本
└── docs/       文件地图、决策、问题台账、验收截图
```
