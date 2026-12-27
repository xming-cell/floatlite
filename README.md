# FloatLite

[![CI](https://github.com/xming-cell/floatlite/actions/workflows/ci.yml/badge.svg)](https://github.com/xming-cell/floatlite/actions/workflows/ci.yml)

低内存的 Windows 桌面常驻悬浮窗。核心取舍：**常驻的只有 Rust 原生壳**（托盘、悬浮球、全局热键、窗口管理），**界面（WebView2 + Vue）按需创建、关闭即销毁**；不常驻 Electron/Python/Node 运行时。

## 当前状态（2026-12-27）

- **已完成**：001–012b、013a–013d（tag `slice-001` … `slice-013d`）；013d 为最新已人工验收片（2026-12-26 用户确认收口：检索等待状态卡与可展开来源列表，纯前端）。当前代码完整 `scripts/check.ps1` → `CHECK OK`（274 passed / 6 ignored，含 release 构建）。
- **当前阶段**：**014 本地只读工具与工具卡片**进行中（`SLICES/014.md`）：calculate / convert_units / solve_equations / current_datetime 纯 Rust 只读工具 + 通用可展开工具卡片与 assistant `tools` 痕迹；实现、单测与 host 合成预览已完成，等待 Win11 VM release 人工验收（D027），CURRENT 保持进行中。013d 收口证据见 `SLICES/013d.md` 与 `docs/shots/013d-*.png`；014 预览见 `docs/shots/014-*.png`。013c 遗留 ISSUE-0031–0033 仍 deferred。
- **开工入口**：只读根目录 `CURRENT.md` 与它指向的 `SLICES/<编号>.md`（或 issue）；每片档案在 `SLICES/`。历史 `LOG.md` / `TROUBLESHOOTING.md` / `docs/decision-log.md` 只按关键字查，不要整读；旧条目中的 `SPEC.md` 验收记录已迁入 `SLICES/<编号>.md`。
- **未决台账**：`docs/issues/README.md`（1 open + 10 deferred）；ISSUE-0030 已随 013a 解决并删除，ISSUE-0026/0029 已随 012b 解决并删除，0025/0027/0028 已随 012 解决并删除；013c 遗留 ISSUE-0031–0033 均为 deferred。决策按编号/主题查 `docs/decision-log.md` 顶部索引（最新 D037）。
- **已知限制**：打开面板内存仍由 WebView2 主导（ISSUE-0001 open，按 D019 / D031 保留现状）；012 的 Keenable 等匿名免 key 端点可能限流/变更（失败回退 Bing，D035 重审触发），实时 searching/failed 状态行沿用 011 mock 验收、切会话/缩放未单独 VM 取图；007b 的检索失败 / HTML 回退只做单测，部分中文问句在 Bing 兜底路径仍可能只返回通用页；`read_page` 只读公开 http/https（不执行 JS、不解析 PDF、不走浏览器），长页定位依赖模型 `find`，013b 干净基线中 needs_body 仅 2/5 主动读页；013c prompt-v5 的 needs_body 5/5 调用、3/5 成功（body-02/05 超时），p95 读页长尾仍高，VM 经 proxy 的 read_page 多次超时/未取得可用正文；此前 `sources=0` 已查明是评测 harness 在 Reset 时误清来源（前端与 worker 不丢），已修 harness；014 本地工具只在 host 单测与合成事件预览验证，Win11 VM release + 真实端点 function calling 尚未人工验收；方程工具仅覆盖一元一次/二次、二元一次方程组、比例与有界数值根，不做任意符号计算；划词 UIA 只实测记事本 / Edge（ISSUE-0019 deferred）；CI（GitHub Actions `windows-latest`）只跑 `scripts/check.ps1 -SkipInstall -Fast` 快速门禁，不替代 VM 真机验收，也不做自动发布（D037）。
- **默认验收环境**：Windows 11 VM（`DEV.md` §7）；VM 未运行时才在主机做临时实测，并在 `LOG.md` 注明。

2026-12-23 完成 **008 对话视觉重做**（tag `slice-008`，用户五项体验改进第 1 项）：用户消息右对齐气泡、去掉「你」并用更明显的松石浅底；AI 回复无气泡、背景跟随面板画布（不纯白）、去掉每轮标头；正文 15px / 行高 1.7，标题 / 加粗 / 列表 / 代码块 / 表格向豆包看齐；操作行悬停或键盘 `focus-within` 显示，时间移入操作行。完整 `check.ps1` → `CHECK OK`（173 tests / release 28.19s）；视觉证据 `docs/shots/008-*.png`；因 VM 未运行，本片在 host 实测，详见 `SPEC.md` 与 `LOG.md`。

2026-12-23 完成 **009 对话图片预览与复制/另存**（tag `slice-009`，用户五项体验改进第 2 项）：对话内图片与待发送附件点击打开面板内全屏预览，显示原图；滚轮以光标为中心缩放、工具栏放大/缩小/百分比、拖拽平移、双击复位、Esc 或点击遮罩关闭（点击不穿透）；「复制图片」写入系统剪贴板（可粘贴到画图，900×600），「另存为」原生保存 PNG；待发附件同样可预览/复制/另存，清除附件或离开对话时自动关闭。不引入常驻依赖或新进程。完整 `check.ps1` → `CHECK OK`（178 passed / 1 ignored，release 33.66s）；VM release 实测与证据 `docs/shots/009-*.jpg`，详见 `SPEC.md` 与 `LOG.md`。

2026-12-23 完成 **010 划词工具条收起与结果卡固定/关闭**（tag `slice-010`，用户五项体验改进第 3 项）：划词后删除/剪切文字、折叠选区或切换窗口时工具条自动收起，已显示的结果卡保留（位置/内容/生成/朗读不受影响）；同窗口前台每 400ms 用 UIA 核对选区文本（不读剪贴板、日志无文本，UIA 未知不误收）；结果卡所有卡型在关闭左侧新增固定按钮（固定态高亮），未固定点外部关闭整组，固定后外部只收工具条、卡保留，Close/Esc 始终关闭；新划词替换旧卡，同一时间只一张卡。完整 `check.ps1` → `CHECK OK`（185 passed / 1 ignored，新增 7 个单测）；VM release 实测与证据 `docs/shots/010-*.jpg`；fresh 内存空闲 11.82/1.98、工具条 20.91/4.03、结果卡 28.02/8.46 MB，详见 `SPEC.md` 与 `LOG.md`。

2026-12-23 完成 **011 搜索智能化、检索状态行与行内来源**（tag `slice-011`，用户五项体验改进第 4 项）：开启联网时在现有 `ai-chat` worker 内先发一次同模型非流式规划（`temperature:0`、`max_tokens:120`，1–3 个中英文核心查询；失败回退本地清洗单查询），多路检索合并去重并按标题/摘要 token 命中打分取前 5；首轮低相关或解析失败时换词重试一次（最多一次）；对话顶部新增检索状态行（正在搜索… / 已完成搜索，找到 N 篇资料 / 检索失败，已按已有知识回答），历史重开由最新 assistant 的非空 `sources` 推导；正文 `[n]` 改为截断标题 chip（悬停显示标题+摘要+URL，点击经系统浏览器打开，Shift+点击复制 URL），去掉回答末尾统一来源清单；来源元数据以严格 `{title,url,snippet}`（≤5）存进 assistant 消息的 `sources`，不写检索词，日志只记规划/检索响应阶段、条数、耗时与查询个数。不新增常驻依赖、线程或进程。完整 `check.ps1` → `CHECK OK`（195 passed / 1 ignored）；VM release（mock AI + mock Bing：成功 / 悬停 / 点击 / Shift+复制 / 历史 / 低相关重试 / 失败 / 关闭联网）与证据 `docs/shots/011-*.jpg`，内存面板打开 WS 372.12 / Private 108.74 MB、默认 180 s 空闲销毁后回到壳，详见 `SPEC.md`、`LOG.md` 与 D033。

2026-12-24 完成 **012 联网搜索质量与检索词/状态行修复**（tag `slice-012`，对应 ISSUE-0027/0028/0025）：每查询固定串行 `keenable → firecrawl → exa → tavily → bing-rss → bing-html`，Keenable 公开池为首选（中文最佳，宿主机真实网络 6 条固定查询全部 0.47–0.72 s 命中 5 条且相关），新通道单次 8 s / 512 KB、Bing 保留 12 s / 3 次重试、一轮总预算 30 s；新通道低相关改为 token 零命中（中文 bigram），429/5xx Transient、401..=403 BotWall；注入块改为先基于资料直接回答能确认的部分，缺口说明无法证实，可标注谨慎补充但不得编造来源/URL/`[n]`；任务词（简要/详细/帮我查一下等）经规划提示词与本地 `strip_task_words` 双重清洗；检索状态行移入对应 AI 消息顶部（实时按最后 assistant + 当前会话状态，历史按自身 `sources`），`SearchStatus` 协议与 store 未改。不新增 API key、付费通道或常驻进程/线程。完整 `check.ps1` → `CHECK OK`（204 passed / 2 ignored）；VM release 真实网络实测（三路 `provider=keenable hits=5`、答案引用与行内来源、状态行与历史重开，证据 `docs/shots/012-*.png`），关闭面板 5 s 内存 WS 98.32 / Private 103.38 MB（8 进程含挂起面板与 6 WebView2），详见 `SPEC.md`、`LOG.md` 与 D035。

2026-12-25 交付 **013b 按需读正文与深度补搜（`read_page`）**（待人工验收，D036）：新增 `src/ai/web_page.rs`（仅公开 http/https、拦截本机/私网与重定向、2 MiB 响应/6000 字抽取/取消与截止、主文与标题/日期抽取、`find` 全词/部分词/2400 字节选回退、120 s/16 条 LRU 缓存、无本地 DNS 时 `223.5.5.5` JSON DoH 回退）；工具循环新增每回答最多 3 次读页，与 4 次搜索共享 20 s 预算，证据 `[n]` 跨轮稳定 ≤8、读页后可按新实体补搜 1–2 轮、引用校验不编造、协议失败/DSML 标记回退固定管线；状态行新增阅读/补搜阶段。固定评测 35 题（7 类）以 tools / search_only / fixed 三模式共 95 次真实运行：tools pass 21/30、answer 29/30、evidence 19/25、citation 21/25、读页 2/5；search_only pass 27/30；fixed（含 fallback 5 题）pass 10/35；引用全部在证据内（153/153、158/158、46/46）。真实 VM release 验收读正文、来源冲突、Skydive 两轮、时效英文、无需搜索、历史重开、停止/Esc、无残留与内存（面板打开 WS 157.8 MB / Private 120.7 MB，空闲 180 s 销毁后壳 5.0 MB）；完整 `check.ps1` → `CHECK OK`（254 passed / 6 ignored）。详见 `SLICES/013b.md`、`LOG.md` 与 `eval/search-eval-report.json`。2026-12-25 人工复测反馈：用户实测搜索能力较之前有提升但耗时更长，模型自评也不完善；已转入 013c 收敛，不单独验收（见 `CURRENT.md` / `SLICES/013c.md`）。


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
托盘与窗口图标在 2026-12-17 图标修订中更新为 `assets/icon.ico`（`include_bytes!`）；exe 文件本身的图标资源（RT_ICON）已于 2026-12-18 由 `build.rs` 调 `rc.exe` 嵌入 9 档图标（见 D021）。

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

### 009（2026-12-23，release，Windows 11 VM 2258×1360@96 DPI，`C:\FloatLiteTest\floatlite-009.exe`，种子会话 900×600 PNG）
- 内存（仅 floatlite 与其 msedgewebview2 子进程树）：面板打开（历史含图并挂待发附件）8 进程 / 6 个 WebView2，WS 164.43 / Private 113.63 MB；关闭面板后默认 180 s 空闲销毁，随后 1 进程 / 0 个 WebView2，WS 1.86 / Private 4.41 MB。008 为 host 基线（打开 496.07 / 244.16 MB、关闭 14.38 / 2.13 MB），跨 host / guest 不可直接比较；同 guest 006c 面板 323.24 / 94.55 MB。
- 功能验收：历史消息图片与待发附件均打开 900×600 原图预览；按钮放大 125%、滚轮 149%、拖拽、双击复位 100%；Esc 关闭保留面板、点遮罩关闭不穿透；复制后 guest 剪贴板读到 900×600，并粘贴到画图显示 900×600（`009-paint-paste.jpg`）；另存历史图片 4,709 B 与源文件 SHA256 一致，待发附件 64,169 B 回读 900×600 画面一致；预览打开时移除待发附件自动关闭并清除（日志 `CloseImagePreview` + `Ai(AttachmentClear)`，`009-auto-close.jpg`），打开历史时自动关闭。证据 `docs/shots/009-*.jpg` 与 `SPEC.md` 验收记录。
- 门禁：完整 `scripts/check.ps1` → **178 tests passed / 1 ignored** / `CHECK OK`（release 33.66 s）；前端 `vue-tsc` + `vite build`、fmt、clippy 通过。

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

## 文档怎么读

`CURRENT.md`（唯一开工入口：当前任务/状态与指向）→ 它指向的 `SLICES/<编号>.md`（当前片一页纸/验收记录）或 `docs/issues/…` → 改代码时 `docs/FILEMAP.md`（唯一文件地图 / 链路 / 排障路由）→ `AGENTS.md`（规则与命令）。`SLICES/README.md` 是切片索引；`LOG.md` / `TROUBLESHOOTING.md` / `docs/decision-log.md` 只按关键字查，不要整读；本文件的“当前状态”与实测数据用于概览。问题编号规则与水位见 `docs/issues/README.md`。`DEV.md` 是本地 dev 模式速查，`frontend/design/README.md` 是 002 视觉基线。

## 目录

文件级地图（每文件职责、端到端链路、症状 → 文件排障）见 `docs/FILEMAP.md`（唯一来源）。顶层：

```text
floatlite/
├── src/        常驻壳（Rust + Win32）
├── frontend/   Vue 3 + Vite 面板（单 HTML 产物）
├── assets/     图标
├── scripts/    门禁与实测脚本
├── CURRENT.md  当前任务/状态唯一入口
├── SLICES/     每片档案与索引（README.md）
└── docs/       文件地图、决策、问题台账、验收截图
```
