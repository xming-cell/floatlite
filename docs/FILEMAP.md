# FILEMAP · FloatLite 文件地图（唯一来源）

这是找代码的第一站。**新增 / 移动 / 删除源文件或改变模块职责时，只更新本表**；AGENTS / README 不再维护第二份目录。
流程与规则看 `AGENTS.md`，不可逆决策看 `docs/decision-log.md`，历史记录看 `LOG.md`，踩过的坑看 `TROUBLESHOOTING.md`。

## 架构与链路

- 常驻壳（Rust + Win32）：`main` → `app::run_from_env` → 消息循环 `State` → 托盘 / 热键 / 悬浮球 → 原生快窗（`ui::quick`）或面板调度（`panel_host`）。
- 面板：壳拉起 `floatlite.exe --panel` → `panel_child` 建窗口、WebView2、自定义协议加载内嵌前端 → 前端经 `window.chrome.webview.postMessage` 发 JSON → `panel_child` → `panel_host` → `app` 的 `State` → `ai::engine`（配合 `ai::protocol` / `history` / `http` / `sse` / `config` / `credentials`）→ `AiEvent` 原路返回前端。
- 壳 ↔ `--panel` 子进程协议：`src/core/protocol.rs`（`ShellToChild` / `ChildToShell`）。
- 前端 ↔ Rust AI IPC：`src/ai/protocol.rs`（`AiRequest` / `AiEvent`），入口校验在 `src/core/ipc.rs`（命令白名单，前端数据不可信）。
- 划词：`selection/mod.rs`（LL 钩子 / 控制器 / 状态）→ `selection/capture.rs`（UI Automation 选区 + 上下文）→ `core/selection.rs` + `core/selection_cards.rs`（限制 / 布局 / 提示词 / 卡片解析 / 上下文）→ `selection/ai.rs`（一次性请求，不入历史）或 `ui/selection.rs`（工具条 / 结果卡）；选区 / 结果朗读由 `selection/mod.rs` → `tts/mod.rs`（按需 SAPI/OneCore SpVoice）；底部追问经 `panel_host` → `panel_child` → 前端 `Ask` → `engine::start_ask` 写历史。
- 截图：`capture.rs`（GDI BitBlt / 剪贴板）→ `ui/region.rs`（选区覆盖窗）→ `imaging.rs`（规范化 / 缩略图）→ 前端图片附件 → `ai/history.rs` 图片目录。

## 文件表

### 壳与生命周期
- `src/main.rs` — 薄入口；`src/lib.rs` — 模块声明 + `run_from_env`
- `src/app.rs` — 消息循环、`State`、托盘菜单、全局热键、快窗 / 面板调度、单实例、失败兜底与退出
- `src/cli.rs` — 参数解析（`--dev-url` / `--devtools` / `--log-file` / `--panel` / `--panel-idle-seconds`）
- `src/events.rs` — 全局 `Event` 队列与唤醒；`src/logging.rs` — 文件日志
- `src/panel_host.rs` — 壳侧子进程管理、stdin 行 JSON、退出宽限；`start_ask` 等命令在此转发
- `src/panel_child.rs` — `--panel` 子进程：独立窗口、WebView2 挂起/销毁、自定义协议（含当前图片预览 token 的 `/image/<token>`，`no-store`）、IPC 分发（含 `open_url` 用系统浏览器打开、图片预览复制/另存与待发 PNG 下发）
- `src/panel_state.rs` — 面板位置/尺寸持久化 `%LOCALAPPDATA%\FloatLite\panel.json`

### 纯逻辑 `src/core/`（全部有单元测试）
- `geometry.rs` — 悬浮球几何；`layout.rs` — 面板定位 / 最小尺寸 / 工作区夹紧
- `ipc.rs` — 面板命令白名单与 `AiRequest` 入参校验（`open_url` 只放行 http/https；`image_preview` 取来源只认 message/pending 精确字段）；`protocol.rs` — 壳 ↔ 子进程协议（含 `image_data` / `image_request`）
- `selection.rs` — 划词限制 / 布局 / 提示词 / 请求体 / 设置；`selection_cards.rs` — 上下文截断、词典/摘要/搜索轻排版解析、追问交接校验、默认目标语言

### AI `src/ai/`
- `engine.rs` — 对话状态机、流式、停止/重试、测试连接、`start_ask`、写历史；联网检索在现有 `ai-chat` worker 线程内执行：支持工具时走 `web_search` + `read_page` 工具循环（快档 1 次、深档再补 2 次、每回答最多 3 次读页、共享总预算 20 s、累计证据 ≤8 且编号跨轮稳定、引用编号过滤；读页成功/失败、补搜阶段发 `SearchStatus`，证据不足时由模型补搜 1–2 轮）；014 起联网关闭时仍提供 `calculate` / `convert_units` / `solve_equations` / `current_datetime` 本地只读工具（每回答最多 8 次），与联网工具共用循环/取消/回退（400/422/非法 tool_call 回退普通对话或固定管线），本地工具结果只进当轮 `extra`，执行后发 `WorkerEvent::ToolTrace` 并挂到 assistant `tools`（不写日志输入输出）；用户明确要求联网但首轮未调工具时确定性补搜一次；`Source` 随 `SearchStatus done` 挂到当前 assistant 消息的 `sources`，失败不阻断回答；工具轮重置正文用 `WorkerEvent::Reset` → `delta_reset`；页面正文只进入当次请求的 tool 消息，不写历史
  - 019：`AiService` 保留草稿，`handle_request(DraftSet)` 写本地草稿文件（内容不进日志）；每次 `sync_event` 带回 `draft`，`new()` 启动时从文件恢复；历史/发送语义不变。
- `draft.rs` — 019 输入框未发送草稿持久化（`%LOCALAPPDATA%\FloatLite\draft.json`，原子写、严格 `{version,text}` 校验、200k 字符上限/拒绝 NUL；缺失或损坏按空草稿处理；内容不写日志）。
- `tools.rs` — `web_search`（queries/freshness/lang）与 `read_page`（url/find）工具 schema、参数解析与校验（find ≤100 字、url ≤2048）、流式 `tool_calls` 分片合并、`SearchBudget` 快慢档/硬上限、协议拒绝状态判定、`CitationFilter` 只放行 `1..=证据数` 的 `[n]`
- `local_tools.rs` — 014 纯 Rust 本地只读工具：`calculate`（有限长度表达式解析/求值，+ - * / ^、括号、sqrt/abs、pi/e、百分号）、`convert_units`（长度/面积/体积/质量/温度/速度/时间/数据/压力/能量，温度仿射，数据 KB 十进制/KiB 二进制）、`solve_equations`（一元一次/二次、二元一次方程组、比例、sqrt/abs 有界数值实根）、`current_datetime`（Win32 本地/UTC 时间与 Unix 毫秒）；工具 schema、参数校验、执行上限 8 与错误文本；不联网/不读文件/不执行代码
- `web_page.rs` — `read_page` 网页读取：仅公开 http/https、拦截本机/私网 IP 与域名（含重定向后）、最多 5 次重定向、响应体 2 MiB / 抽取 6000 字 / 单次 20 s 截止与取消；抓取后去脚本/导航抽主文（`article`/`main` 优先）与标题/站点/发布日期；`find` 不区分大小写 AND 匹配句及上下文，无全词命中回退含部分关键词的句子，仍无命中回退开头 2400 字节选；系统 DNS 为空/失败时走 `223.5.5.5` JSON DoH（仅用于解析与私网校验）；内存 TTL 缓存 120 s/16 条；拒绝 PDF/图片/JSON 等非文本；可注入 fetcher/resolver 便于单测
- `protocol.rs` — 前端 ↔ Rust 的 `AiRequest` / `AiEvent` 与字段校验（含 `web_search` 开关、`search_status` 事件：`phase searching/supplementing/reading/done/failed` + `provider/hits/elapsed_ms/injection_tokens/sources`、`delta_reset` 正文清空事件、`tool_trace` 本地工具痕迹事件：`session_id/index/name/status/input/output`；来源 ≤8，各阶段严格校验条数对应；工具痕迹严格长度/键校验）
  - 019：`AiRequest::DraftSet{text}` 与 `AiEvent::Sync{draft}`；长度/字符校验，Debug 只输出 `text_chars`（草稿不落日志）。
- `history.rs` — 每会话 JSON 历史、消息 / 图片元数据、校验（assistant 可选 `sources[{title,url,snippet}]` 严格校验 ≤8、可选 `tools[{name,status,input,output}]` ≤8 且仅 assistant；user 不得带 sources/tools；旧会话无该键兼容；工具痕迹仅用于展示，不参与请求上下文/上下文估算；日志不写检索词与来源）
- `http.rs` — WinHTTP 流式与错误/超时；`RedirectPolicy` 决定是否跟随 3xx（AI 请求恒 `Never`，搜索用 `Follow`），响应头暴露 `Location` / `Content-Type`；`sse.rs` — SSE 解析
- `search.rs` — 联网搜索：三槽并发 `keenable|tavily → firecrawl|exa → bing-rss|bing-html`（槽内串行补位、每槽首份通过即停、单轮 20 s 硬截止，Keenable/Firecrawl/Exa MCP/Tavily keyless 纯 Rust 适配器与解析，新通道 8 s / 512 KB，Bing 12 s / 3 次重试）、时效过滤与日期加权、查询缓存（300 s / 32 条 LRU）、`provider` 去重拼接 ≤40、错误分类（429/5xx Transient、401..=403 BotWall）、收紧的相关性守卫（多 token 需命中 2 个，中文 bigram + ASCII 实体）、canonical URL 合并、渠道共识/官方/标题摘要/日期/中文 bigram 排序（候选 10 → 最多 8）；查询形成 `build_query_plan`（原始问句必为首路，模型/本地补 1–2 路，短追问经 `resolve_follow_up` 带上文专名，时效词路由）；`evidence_is_sufficient` 实体 + 时效校验、`explicit_search_requested` 否定词感知；`build_injection_block`（含站点/日期/通道元数据与引用规则）、`build_failure_block`；`prepare_query`/`strip_task_words` 任务词清洗；查询与命中正文只在内存/会话 JSON
- `config.rs` — 配置读写/校验（含可选 `context_limit` / `web_search`，不含密钥）；`context.rs` — token 粗估（运行时供检索注入块计数）、`ContextUsage` 编解码、超长错误与 `include_usage` 拒绝识别；`credentials.rs` — Windows 凭据管理器（仅 Rust）

### 划词 `src/selection/`
- `mod.rs` — 低层钩子、捕获/释放、工具条/结果卡状态机（结果卡固定、选区消失/切窗自动收起、同一时间单卡）、复制、TTS 朗读状态/声音菜单/回退提示、底部追问交接进面板
- `capture.rs` — UI Automation 选区捕获与选区一致性核对（`spawn_selection_check` 短命线程，只读 UIA、不读剪贴板）；`ai.rs` — 一次性流式请求
- `settings.rs` — 开关 / 上下文 / 声音 `voice_id` 持久化 `selection.json`（默认关闭、自动选声）

### 本地朗读 `src/tts/`
- `mod.rs` — Windows SAPI 桌面 + OneCore 声音枚举（`SetVoice` 验证、去重、语言标签）、自动选声、按需 `SpVoice` 异步朗读 / 停止 / 完成轮询 / 释放；不常驻 COM 或线程，日志只记 voice id 与时长

### 原生 UI `src/ui/`
- `orb.rs` — 分层悬浮球（`UpdateLayeredWindow` 自绘，双气泡，五态）
- `quick.rs` — 原生快窗：QW-1 加载 / QW-3 失败兜底（GDI 自绘，20px 圆角）
- `selection.rs` — 划词工具条 / 结果卡 / 声音菜单（`FloatLiteSelectionToolbar2` / `FloatLiteSelectionResult2` / `FloatLiteSelectionVoiceMenu`，GDI，无焦点；含朗读/停止按钮、喇叭、底部追问输入；结果卡固定 Pin 按钮、`hide_toolbar`、`owns_window`）
- `region.rs` — 005 截图选区覆盖窗（手动框选、8 把手、标签、工具条、缩放预览）

### 截图与图片
- `src/capture.rs` — GDI BitBlt 抓屏、DIB 转换、剪贴板写入；`src/imaging.rs` — 解码/缩放/PNG/缩略图（含预览用 `decode_png_bgra`：白底合成 RGBA→BGRA）、16MB 与最长边限制

### 平台 `src/platform/`
- `win.rs` — 宽字符串 / HINSTANCE / 窗口类注册 / 错误弹窗 / 图标；`tray.rs` — `Shell_NotifyIconW` 包装

### 前端 `frontend/src/`（Vue 3 + Vite + TS，单文件产物）
- `main.ts` — 入口；`App.vue` — 对话/历史/配置三屏切换与外壳
- `store/ai.ts` — 状态、IPC 请求/事件 reducer、流式与历史（含联网开关与检索状态、`tool_trace` 追加到当前 assistant 消息且 ≤8 条、图片预览状态与 URL 校验）；`lib/ai.ts` — WebView2 IPC 封装与 `ToolTrace`/`tool_trace` 类型
  - 019：首次 `sync` 仅在本地草稿为空时以 `event.draft` 回填；`watch(state.draft)` 每次变化即时发 `draft_set`（发送/新建会话/清空及翻译按钮填入均走同一路径）。
- `components/ChatView.vue` — 对话/输入/附件/错误/联网开关、每条 AI 消息的检索状态模型（实时按最后 assistant + 当前会话状态，历史按自身 `sources` 推导；`reading` 等无来源快照回退到消息已保存 sources）、无检索时的空正文等待提示、行内来源 chip 数据、工具卡片接入；`SearchActivity.vue` — 检索状态卡（搜索/补搜/阅读/完成待答/失败）与可折叠、可点击的来源列表；`ToolActivity.vue` — 014 通用本地工具卡片（摘要/计数/成功失败、详情展开收起、等待正文默认展开、正文开始自动收起、历史默认收起、`aria-expanded/controls` 键盘可达、支持减少动效）；`ImagePreview.vue` — 全屏图片预览遮罩（缩放/拖拽/复位/复制/另存/关闭）；`ConfigView.vue` — AI 配置/模型列表/测试连接/密钥显隐；`HistoryView.vue` — 历史/搜索/删除清空
- `components/MarkdownBody.vue` — Markdown 安全渲染；正文 `[n]` 渲染为截断网站标题 chip（`.md-cite`，原生 `title` 显示标题+摘要+URL，左键/Enter 经 `open_url` 交系统浏览器，Shift+点击复制 URL，可键盘聚焦）；`ChatErrorAlert.vue` — 错误条；`Icon.vue` — 图标
- `lib/markdown.ts`（含正文 `[n]` 引用改写、来源标题截断、`.md-cite` 点击/复制 URL 判定） / `format.ts` / `clipboard.ts` / `context.ts` — 渲染/格式化/剪贴板/上下文估算与格式化；`env.d.ts` — 类型声明

### 脚本与文档
- `scripts/check.ps1` — 门禁（安装→构建→fmt/clippy→测试→build）；`mem.ps1` — 进程树内存；`latency.ps1` — 热键→快窗首帧；`test-launch.ps1` — 临时 LOCALAPPDATA 隔离启动；`gen_icon.py` — 生成图标
- `eval/` — 搜索固定评测：`search-eval.json`（35 题夹具）、`search-eval-report.json`（最近全量报告）、`README.md`（评测手册与 013c 复测协议）、`runs/013c/`（归档报告）；入口是 `src/ai/engine.rs` 的 ignored 测试 `live_search_eval_manual`，只供真实端点手动评测，不是产品运行时
- `docs/FILEMAP.md` — 本表；`docs/decision-log.md` — 不可逆决策；`docs/issues/` — 问题台账；`docs/shots/` — 验收截图
- `CURRENT.md` — 当前任务/状态唯一入口；`SLICES/` — 每片档案与 `README.md` 索引；`README.md` — 用户向概览/实测；`LOG.md` — 各片记录；`TROUBLESHOOTING.md` — 实测坑；`DEV.md` — dev 模式速查；`frontend/design/` — 002 视觉基线

## 症状 → 先看哪里

| 症状 / 改动 | 首先读 |
|---|---|
| 悬浮球位置/外观、热键 | `core/geometry.rs`, `ui/orb.rs`, `app.rs` |
| 面板不出现 / 大小位置错 / 残留进程 | `app.rs`, `panel_host.rs`, `panel_child.rs`, `core/layout.rs`, `panel_state.rs` |
| 面板白屏 / 点击无响应 / 命令被拒 | `panel_child.rs`, `core/ipc.rs`, `frontend/src/store/ai.ts` |
| AI 请求失败 / 流式断 / 停止重试 | `ai/http.rs`, `ai/sse.rs`, `ai/engine.rs`, `ai/protocol.rs` |
| 历史/会话恢复/缺图 | `ai/history.rs`, `ai/protocol.rs`, `frontend/src/store/ai.ts` |
| 未发送草稿关闭/重开丢失 | `ai/draft.rs`, `ai/engine.rs`, `ai/protocol.rs`, `frontend/src/store/ai.ts`, `frontend/src/lib/ai.ts` |
| 联网搜索不触发 / 检索失败 / 工具调用异常 / 引用链接打不开 / 检索资料明细为 0 | `ai/search.rs`, `ai/engine.rs`, `ai/tools.rs`, `ai/http.rs`, `core/ipc.rs`, `panel_child.rs`, `frontend/src/store/ai.ts`, `frontend/src/components/ChatView.vue`, `frontend/src/components/MarkdownBody.vue`, `frontend/src/lib/context.ts` |
| 网页读取失败 / 被拦截或重定向 / 正文抽取不对 / 日期缺失 / 阅读或补充搜索阶段不显示 | `ai/web_page.rs`, `ai/engine.rs`, `ai/tools.rs`, `ai/protocol.rs`, `frontend/src/store/ai.ts`, `frontend/src/components/ChatView.vue` |
| 检索状态卡不显示 / 阶段或动画不对 / 来源列表不展开或点击不对 / 行内来源 chip 不出现 / 历史重开无来源 | `ai/engine.rs`, `ai/protocol.rs`, `ai/search.rs`, `ai/history.rs`, `frontend/src/components/ChatView.vue`, `frontend/src/components/SearchActivity.vue`, `frontend/src/components/MarkdownBody.vue`, `frontend/src/store/ai.ts`, `frontend/src/lib/markdown.ts` |
| 本地工具不调用 / 计算、单位换算或方程结果不对 / 工具卡片不显示、不展开 / 历史工具痕迹缺失 | `ai/local_tools.rs`, `ai/tools.rs`, `ai/engine.rs`, `ai/history.rs`, `ai/protocol.rs`, `frontend/src/store/ai.ts`, `frontend/src/components/ToolActivity.vue`, `frontend/src/components/ChatView.vue`, `frontend/src/components/Icon.vue` |
| 配置 / 密钥 / 模型列表 | `ai/config.rs`, `ai/credentials.rs`, `frontend/src/components/ConfigView.vue` |
| 划词不出 / 选区为空 / 工具条位置 | `selection/mod.rs`, `selection/capture.rs`, `core/selection.rs`, `ui/selection.rs` |
| 工具条不收起 / 固定无效 / 切窗误收 | `selection/mod.rs`, `selection/capture.rs`, `ui/selection.rs` |
| 追问进面板 / 写历史 / 多轮 | `selection/mod.rs`, `core/selection_cards.rs`, `core/protocol.rs`, `panel_host.rs`, `panel_child.rs`, `frontend/src/store/ai.ts`, `ai/engine.rs` |
| 结果卡解析 / 上下文 / 目标语言 / thinking 回退 | `core/selection_cards.rs`, `core/selection.rs`, `selection/capture.rs`, `selection/ai.rs` |
| 朗读无声 / 声音缺失 / 回退提示 / 朗读不停止 | `src/tts/mod.rs`, `selection/mod.rs`, `ui/selection.rs`, `core/selection.rs` |
| 声音菜单不出 / 位置错 / 点外部不关 | `selection/mod.rs`, `ui/selection.rs` |
| 截图选区 / 缩放预览 / 剪贴板 | `capture.rs`, `ui/region.rs`, `imaging.rs` |
| 图片预览打不开 / 缩放拖拽异常 / 复制另存失败 | `panel_child.rs`, `imaging.rs`, `store/ai.ts`, `components/ImagePreview.vue`, `core/ipc.rs`, `core/protocol.rs` |
| 内存超标 / WebView2 残留 | `app.rs`, `panel_host.rs`, `panel_child.rs` + `scripts/mem.ps1` |
| 日志缺信息 | `logging.rs` 与对应模块；隐私规则：不记文本/密钥 |
| 搜索质量 / 耗时评测、固定题集、复跑与失败归因 | `eval/README.md`, `eval/search-eval.json`, `src/ai/engine.rs`（`live_search_eval_manual`）；当前计划 `SLICES/013c.md` |

## 定位步骤

1. 找能稳定复现的症状；看 `%LOCALAPPDATA%\FloatLite\logs\floatlite.log`。
2. 按上表只读 1–2 个相关文件（每个文件顶部 `//!` 一行说明职责）。
3. 纯逻辑先补/跑单测（`cargo test`）；UI/交互按 `AGENTS.md` 去 Windows 11 VM 实测。
4. 完成信号：`scripts/check.ps1` 退出 0 + `CHECK OK` + 实测记录。
