# SPEC · 006d 朗读与换声音

> 状态：已完成（2026-12-21，tag `slice-006d`）。设计依据 D029 第 7 条与 `frontend/design/screens/selection-v2.html` SEL2-2 / SEL2-12 / SEL2-13；范围依据 SLICES 006d、ISSUE-0018。
> 固定读取顺序：README → SLICES → SPEC（本文件）→ LOG → TROUBLESHOOTING → docs/decision-log.md。

## 一句话目标
在划词工具条末尾加第 5 个按钮「朗读」，并在结果卡（正文 / 翻译词典词头、音标、译文）提供同一套朗读与停止入口；用 Windows 本地 SAPI/OneCore 声音按需朗读，自动或手动选声音并持久化到 `selection.json`，读完即释放；不联网、不新增常驻进程、不写历史、日志只记 voice id 与时长。

## 为什么现在做
- 006c 已落地工具条 v2 / 结果卡 v2；SEL2-12 的朗读入口、SEL2-13 的规则与 D029 第 7 条已定稿；ISSUE-0018（Windows 本地 TTS）自 006a 起 deferred 到本片。
- 用户需要划词后不离开当前应用即可听选区或结果；多语言文本按语言自动选声音；手动换声跨重启记住。

## 做什么

### 1. 工具条第 5 按钮
- 按钮顺序 `AI 搜索 / 翻译 / 总结 + 分隔条 + 复制 / 朗读`；工具条宽 368 逻辑 px（设计约 371；按钮宽 `[82,66,66,66,66]`、间距 2、分隔条 8、内边距 4），高 40 / 按钮高 32 与既有样式不变，不抢焦点。
- 左键「朗读」用当前声音（手动或自动）朗读当前选区全文。任一朗读进行中时同一位置显示等宽「停止」（喇叭换停止方块图标），点击停止；其他按钮与布局不因状态改变宽度。
- 右键「朗读」（小菜单入口）打开声音菜单（见第 3 节）。
- Esc / 点击外部 / 选区变化 / 关闭 / 退出等既有收起路径都停掉当前朗读。

### 2. 结果卡与词典喇叭
- 结果卡 header 加喇叭按钮（与复制 / 重转 / 停止 / 关闭同组、同 28px 图标按钮样式）；左键朗读结果正文（Markdown 去标记后的纯文本 / 翻译展示译文），正在读该正文时按钮变停止图标，点击停止；右键喇叭打开声音菜单。
- 翻译词典卡在词头、音标行、译文/释义区各加一个小喇叭：词头喇叭读词头原文；音标喇叭读词头（用英文声音，有英/美声音按需要选，缺省英文自动）；译文喇叭读译文/释义文本（不含词性标记、搭配、例句）。
- 同一时间只有一个朗读会话：新朗读先停旧的，读完自动结束并复位；朗读状态只影响相关喇叭/工具条按钮图标与提示，不改卡片正文与高度。
- 句段翻译卡只保留 header 喇叭（读译文），正文不加喇叭。

### 3. 声音菜单
- 标题「朗读声音」；首项「自动选择」（badge「推荐」、desc「中文用中文声音，英文用英文声音」、radio 选中表示 voice_id 为空）；随后按系统枚举列出声音：名称（去掉 ` Desktop` 后缀）+ 语言标签 +「· 系统声音」。
- 点击某声音：写入 `selection.json` 的 `voice_id`（null=自动）并立即生效、跨重启保持；菜单关闭。若正在朗读，用新声音从头重读当前段落。
- footer「右键「朗读」打开 · 选择会记住 · 实际列表以系统声音为准」。
- 菜单为独立不抢焦点的分层窗口：工具栏右键时在工具条下方左对齐并夹紧工作区；结果卡右键时在卡片下方/喇叭附近夹紧。纳入 `contains_point`；点外部 / Esc / 选区变化时关闭并收起整套 UI（沿用现状）。
- 声音列表为空时菜单显示「系统没有可用的朗读声音」。

### 4. 选声与回退
- 自动选择：按待读文本语言（复用 `mostly_chinese` 判定：汉字占非空白字符一半以上→中文，否则英文）优先匹配语言的声音（zh* / en*），找不到则取第一个可用声音。
- 手动 `voice_id` 不存在 / 枚举失败：回退自动选择并轻提示「所选声音不可用，已回退自动选择」；不写坏配置、不阻断操作。提示在卡片可见时显示在卡片底部提示行，无卡片时用工具条上方 toast（复用复制 toast 样式，约 2.4 秒）。
- 系统无可用声音：轻提示「系统没有可用的朗读声音」，不启动朗读。
- `selection.json` 的 VERSION 仍为 1，新增 `voice_id`（null 或 token id 字符串，如 `HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech\Voices\Tokens\TTS_MS_ZH-CN_HUIHUI_11.0`）；旧文件缺字段按 null（自动）读取；未知字段仍拒绝。

### 5. 本地 TTS 引擎（Rust）
- 新增 `src/tts/mod.rs`：在已有主线程 COM STA 上按需创建 SAPI `SpVoice`，`Speak` 以 `SPF_ASYNC | SPF_IS_NOT_XML` 异步朗读；停止用 `Speak("", SPF_PURGEBEFORESPEAK)` 清空并释放；读完（`GetStatus` 见 `SPRS_DONE`）释放 voice；控制器只保留 voice id / 来源 / 开始时间，不常驻 COM 对象或线程。
- 声音枚举：`ISpObjectTokenCategory::SetId` 枚举 `SPCAT_VOICES`（`HKLM\SOFTWARE\Microsoft\Speech\Voices`）与 OneCore（`HKLM\SOFTWARE\Microsoft\Speech_OneCore\Voices`），读 `Attributes\Name` 与 `Attributes\Language`；每个 token 先用 `SpVoice::SetVoice` 验证可用，失败的跳过；按（去 ` Desktop` 后缀的名称 + 语言）去重。枚举按需（打开菜单 / 首次朗读）执行，不常驻。
- 语言标签：至少覆盖 0x0409→「English（United States）」、0x0809→「English（United Kingdom）」、0x0804→「中文（简体）」、0x0404→「中文（繁體）」，其他回退 `Language 0x804` 之类。
- 日志：开始记 voice id（可带 auto/fallback 标记），结束记 voice id 与 duration_ms；绝不记正文、选区、结果内容；不写历史/会话、不读剪贴板、不联网。
- 停止/清理：再点停止、Esc、关闭结果卡（Close）、dismiss、选区变化、开始新的 AI 动作（旧卡片内容被替换）、新朗读、退出（shutdown / Drop）都停止并释放；读完自动复位并重绘。

### 6. 状态与事件
- `Event` 新增右键朗读/声音菜单事件、结果卡 header 喇叭与词典喇叭点击、选择声音事件（命名实现时定，白名单校验）；`src/app.rs` 分发到 `SelectionController`。
- 控制器（`src/selection/mod.rs`）新增朗读状态（当前目标与文本、是否回退、voice 列表缓存、菜单开关、轻提示与截止时间）；tick 轮询播放完成/提示过期并重绘；render 把朗读状态传给工具条（朗读/停止、toast）、结果卡（喇叭/提示）与声音菜单窗口。

## 不做什么
- 不做 007 联网搜索 / 008 工具调用；不接在线 TTS / 第三方语音服务。
- 不新增常驻进程、线程或后台服务；除 windows crate 的 `Win32_Media_Speech` feature 外不引入新依赖。
- 不做语速/音量/音调设置（默认）、朗读历史、字幕、逐词高亮、下载/安装声音引导页面。
- 不改 006c 的卡片排版/翻译/总结/搜索/追问逻辑（只加喇叭按钮、提示行与声音菜单）；不改 `selection.json` 其它字段语义；不改前端面板。
- 不因朗读写历史/会话，不读剪贴板，不抢焦点，不新增全局热键。

## 验收与证据方式
| # | 验收项 | 预期 | 证据 |
|---|---|---|---|
| 1 | 工具条 5 按钮 | 顺序 `AI 搜索 / 翻译 / 总结 + 分隔条 + 复制 / 朗读`；宽 368（约 371）、高 40；朗读中同位置等宽「停止」；不抢焦点 | release 截图 + 布局/命中单测 |
| 2 | 选区朗读 | 左键朗读选中中文/英文文本，有声输出；停止按钮 / 再点停止有效 | VM release 实测（分时截图 + 日志 voice id / 时长） |
| 3 | 结果卡与词典喇叭 | header 喇叭读结果正文并变停止；词典词头/音标/译文喇叭读对应文本；一次只读一段、新朗读停旧的 | release 截图 + 交互 + 单测文本选择 |
| 4 | 声音菜单与持久化 | 右键朗读打开菜单：自动选择（推荐）+ 系统声音列表 + footer；选择写入 `selection.json` `voice_id`，重启保持；自动按文本语言选中文/英文 | release 截图 + selection.json + 单测自动选择/标签/配置兼容 |
| 5 | 回退与无声 | `voice_id` 不存在回退自动并轻提示；无系统声音提示不可用 | 单测 + VM 配置注入实测截图 / 日志 |
| 6 | 停止触发 | 再点停止、Esc、关闭卡片、选区变化、新朗读、退出都停止并释放；读完自动复位 | 交互实测 + 日志 |
| 7 | 隐私与资源 | 不联网、无新常驻进程/线程、不写历史、日志无正文；读完释放 voice 无残留；内存不显著增长 | 日志检索 + 进程/内存实测（mem.ps1） |
| 8 | 门禁 | 完整 `check.ps1` 退出 0 + `CHECK OK`（含新增单测） | check.ps1 输出 |

验收截图放 `docs/shots/006d-*.png`；VM 有声环境按用户 2026-12-21 批准已修复 HDAudio 声卡。

## 涉及文件（实现时同步 docs/FILEMAP.md）
- 新增：`src/tts/mod.rs`（声音枚举 / 自动选择 / 朗读 / 停止 / 释放）及必要子模块；`docs/shots/006d-*.png`。
- 修改：`src/core/selection.rs`（工具条 5 按钮布局/命中/动态标签）、`src/selection/settings.rs`（`voice_id`）、`src/selection/mod.rs`（朗读状态机/事件/回退/提示）、`src/ui/selection.rs`（朗读/停止按钮、喇叭图标与按钮、词典喇叭、声音菜单窗口、轻提示）、`src/events.rs`、`src/app.rs`、`src/lib.rs` 或模块声明、`Cargo.toml`（windows `Win32_Media_Speech`）、`docs/FILEMAP.md`、`TROUBLESHOOTING.md`、`SPEC.md`、`LOG.md`、`SLICES.md`、`AGENTS.md`、`README.md`（如涉及实测）、`docs/issues/`（删除 ISSUE-0018）。
- 不改：`frontend/`、`src/ai/*`、panel 协议/子进程、capture。

## 风险 / 待确认
1. OneCore 声音能否被 `SpVoice::SetVoice` / `Speak` 使用未在 PowerShell 验证（COM 晚绑定不暴露 EnumTokens）；实现时先用最小 Rust 探针验证，失败的 token 跳过，桌面 SAPI 声音兜底。
2. 主机与 VM 已装声音不同（Win11 简体中文：桌面 Huihui/Zira + OneCore Huihui/Kangkang/Yaoyao）；VM 实测以实际枚举为准。
3. 富文本朗读需把结果 Markdown / 词典结构转纯文本；长文一次 Speak 的性能未测，只读当前结果（选区已有 8000 字上限）。
4. 声音菜单为独立层窗口：需处理 DPI / 工作区夹紧、不抢焦点、点外部收起、与工具条/结果卡重叠层级与 `contains_point`。
5. 主线程 `GetStatus` 轮询 80ms 与读完释放：需在 VM 实测读完自动复位及停止后无残留发声。

## 006d 验收记录（2026-12-21，tag `slice-006d`）

2026-12-21，release，Windows 11 VM（2258×1360@96 DPI，HDAudio 声卡，guest `%LOCALAPPDATA%\FloatLite`）；完整 `scripts/check.ps1` 退出 0 → **143 tests passed / `CHECK OK`**（release 27.20 s）。证据截图 `docs/shots/006d-*.png`。

| # | 验收项 | 结果与证据 |
|---|---|---|
| 1 | 工具条 5 按钮 | 通过。`006d-toolbar.png`（5 按钮 + 分隔条，朗读喇叭）、`006d-speaking.png`（朗读中同位置红色停止 + 方块）；布局/命中单测覆盖宽 368 与 DPI 缩放。 |
| 2 | 选区朗读 | 通过。自动英文选区 → Zira `start ... mode=selected` / `done duration_ms=4435`；自动中文（voice_id=null）→ Huihui `start 14:25:26.505`；手动 Huihui 朗读 → 再点停止 `stop duration_ms=3135`；`006d-huihui-speaking.png`。 |
| 3 | 结果卡与词典喇叭 | 通过。词头/音标/译文各一喇叭 `006d-dictcard.png`；header 喇叭变停止 `006d-cardspeaking.png`；句段卡仅 header `006d-sentencecard.png`；新朗读停旧 `stop duration_ms=13608` → `start`；音标喇叭强制英文自动 Zira `done 1505 ms`。 |
| 4 | 声音菜单与持久化 | 通过。`006d-voicemenu.png`（自动选择推荐 + 4 个系统声音 + footer）；`006d-cardvoicemenu.png`；点 Huihui 写 selection.json `voice_id`，重启（14:05:01 `selection: enabled`）后朗读仍 Huihui；点自动写 `voice_id:null`；单测覆盖自动选择/标签/配置兼容。 |
| 5 | 回退与无声 | 通过（部分单测）。注入无效 `TTS_MS_XX-GONE_11.0` 重启 → `tts: start ... ZIRA ... mode=fallback`，工具条 toast `006d-fallback.png`、卡片底部提示 `006d-cardfallback.png`，无效 id 未改坏；`NoVoices` 提示由 `speech_result_notice_covers_fallback_and_failures` 与空列表代码路径/单测覆盖（VM 有声环境无法自然构造空列表）。 |
| 6 | 停止触发 | 通过。再点停止 `stop 882 ms`、关闭卡片 `stop 986 ms`（14:11:57）、Esc/选区变化 `stop 975 ms`/`1909 ms`（`006d-esc.png`/`006d-selchange.png`）、退出 `stop 1306 ms`（14:18:26）→ `shell: shutdown complete`/`shell: exiting`；新朗读/新动作停旧；读完 `done` 后自动复位。 |
| 7 | 隐私与资源 | 通过。全量日志 899 行检索选区/结果关键词 0 命中，只有 `tts: start/done/stop voice=... mode=... duration_ms=...`；history 5 个文件在测试期间无新增；`mem.ps1` 空闲 11.79/1.96 MB、朗读中 36.15/7.28 MB、停止后 26.64/6.18 MB，进程树 floatlite 1 / webview2 0；无 SAPI 常驻进程。 |
| 8 | 门禁 | 通过。完整 `check.ps1` → 143 passed / 0 failed / 1 ignored / `CHECK OK`（release 27.20 s）。 |

偏差 / 说明：
- `tts: start` 对有效声音（自动或手动）统一日志 `mode=selected`，仅回退写 `mode=fallback`（原定“可带 auto/fallback”未完全按字面，行为一致）。
- 结果卡 header 喇叭只在完成态 Answer 显示；streaming 时保持停止、错误/未配置无喇叭；词典卡按 SPEC 在词头/音标行/译文各放一个喇叭（设计稿音标行有英/美两个喇叭，未逐个拆分）。
- 无系统声音（空列表）仅在 VM 有声环境用单测/代码路径覆盖，未卸载宿主声音驱动。
- 手动选声后切回自动写 `voice_id:null`，重启保持；无效 id 保留在文件但不阻断（回退自动）。

## 附：006c 验收记录（历史，2026-12-21，tag `slice-006c`）

2026-12-21，release，Windows 11 VM（2258×1360@96 DPI，真实配置 + Windows 凭据，guest `%LOCALAPPDATA%\FloatLite`）；完整 `scripts/check.ps1` 退出 0 → **133 tests passed / `CHECK OK`**（release 44.45 s）；`-SkipInstall -Fast` → 133 tests FAST OK。证据截图统一为 `docs/shots/006c-*.png`。

| # | 结论 | 实测证据 |
|---|---|---|
| 1 | 通过 | 工具条 4 按钮 + 分隔条 + 复制（`006c-toolbar.png`、`006c-toolbar-context.png`）；`src/core/selection.rs` 布局 / 命中单测；`FloatLiteSelectionAsk` 窗口类与工具条「追问」入口已删除（窗口类仅 `FloatLiteSelectionToolbar2` / `FloatLiteSelectionResult2`）；复制 toast 1.5 s（`006c-copy-toast.jpg`），宽度不因 toast 改变；Esc / 点击外部关闭工具条与结果卡、释放选区。 |
| 2 | 通过 | 结果卡 420 宽、最大高 560（`src/core/selection.rs` 常量与 `006c-*` 截图）；骨架 +「正在思考…」+ 已用时 1.2 s（`006c-loading.png`）；8.7 s 脚注「首字等待较久，可停止后重试。」（`006c-loading-8s.png`，mock `/slow/`）；流式正文（`006c-streaming.png`）→ 停止后保留内容、composer 出现（`006c-stopped.png`）；失败卡 + 重试（`006c-fail.png`，mock 500）；未配置卡 + 去配置落到 AI 配置页（`006c-unconfigured.png`、`006c-config.png`）；header 复制结果 / 重转 / 关闭与 header 复制对勾实测。 |
| 3 | 通过 | `allocate` 词典卡（词头 / 英美妙音标 / 词性 / 释义 / 搭配 / 例句，`006c-translate-dict.png`）；英文句段中译 + 原文参考；中文选区默认目标 English（`006c-translate-zh-en.png`）；语言菜单 4 项（`006c-translate-lang-menu.png`），切日本語立即重译（`006c-translate-ja.png`），不写 `selection.json`；词典/句段解析与默认目标映射单测。 |
| 4 | 通过 | 总结 4 条松石要点 +「结论」takeaway（`006c-summary.png`）；AI 搜索段落 / 加粗 / 列表 / 行内代码轻排版，无 `**` 等原始标记，底部注「以上内容来自模型知识，未联网检索。」（`006c-ai-search.png`）；解析单测。 |
| 5 | 通过 | 默认 `context_mode=smart`；旧 `selection.json` 缺字段按 smart（单测）；段落内选词 `chars=8 before=18 after=43`，chip「已带入上下文」；整段 / 无前后文时显示「严格选区」；chip 菜单切智能扩展立即按新上下文重跑（词典卡刷新），写入 `{"context_mode":"smart","enabled":true,"version":1}`，重启保持；前后各 ≤500 字与选区完整单测；strict 设置持久化单测。 |
| 6 | 通过（真实 IME 未实测） | 底部 composer 1–2000 字、空输入发送禁用、生成中 composer 隐藏；Enter 发送（ASCII 输入与剪贴板粘贴均验证）。发送后关卡片 → 面板 ready 后新建会话：history `1a296efd32152c0.json`（1937 B，`origin=selection_ask`、`title=划词追问：…`、4 条消息：首次提示词 / 沿用首次 assistant 回答 / 追问 / 追问回答）；面板标题栏与历史列表「划词追问」徽标（`006c-panel-ask.png`、`006c-history.png`）；继续多轮至 6 条消息（`006c-panel-multiturn.png`，日志 `Ai(Send { session_id: Some("1a296f9661f52c1"), text_chars: 12 … })`）；隐藏后点悬浮球重开恢复同一会话（`006c-panel-restore.png`）；单次动作 history 数不变；未配置落 AI 配置页；面板生成中（mock `/slow/`）发送：卡片保留输入并显示「正在生成中，请先停止当前回复」，不新建会话、不写历史、日志无 `Ai(Ask)`（`006c-busy.png`）；旧 `追问：…` 历史保持可读（`006c-history.png`）。 |
| 7 | 通过 | 计时日志实测 `click_ms / capture_ms / request_ms / headers_ms / first_reasoning_ms / first_content_ms / total_ms` 与 `thinking=off|none`，无正文；真实服务接受 `enable_thinking:false`（`thinking=off`，仅一次请求）；mock `/thinkingreject/` 返回 422 时先带字段请求 → 去掉字段重试成功（`thinking=none`），第二次动作直接不带该字段（进程内缓存）；无专用划词模型配置项。 |
| 8 | 通过 | 卡片显示期间前台窗口仍为 Notepad；Esc / 外部点击关闭并隐藏工具条；剪贴板哨兵 `SENTINEL-006C-3` 在拖选、总结、底部输入 / 发送前后均不变（仅复制按钮写入剪贴板）；全量日志检索选区 / 问题 / 正文关键词命中 0；日志 `SelectionAskRequest` / `AiRequest::Ask` Debug 仅字符数（单测）。 |
| 9 | 通过 | 完整 `scripts/check.ps1` → 133 tests / `CHECK OK`（release 44.45 s）；VM 内存（floatlite + msedgewebview2 子进程树）：空闲壳 1 进程 WS 11.15 / Private 1.68 MB，工具条（UIA 已加载）19.78 / 3.19 MB，结果卡 25.80 / 4.16 MB，面板 8 进程 323.24 / 94.55 MB；首字计时见第 7 项。 |

### 偏差与未覆盖
1. **面板启动超时 10 s → 30 s**（`src/app.rs:61` `STARTUP_TIMEOUT`）：验收期间 VM 经 Windows Update 升级 WebView2 159 后冷启动 8.6–19 s，原 10 s 会误判失败；这是 003 既有逻辑的实测缺陷修复，超出 006c 字面，已同步 README / DEV / LOG / D030。
2. **失败兜底态重新打开面板**：`open_panel` 在 `open && host.is_none()` 时不再直接 return，而是重建子进程；`open_config_panel` / `begin_ask` 统一走该路径，修复面板启动失败后底部追问 / 去配置静默丢失（实测失败态下追问成功拉起面板并派发）。
3. **真实中文输入法组合期回车未实测**：VM 仅用 ASCII 输入与剪贴板粘贴验证 Enter 发送；组合期不提交依赖 `src/ui/selection.rs` `edit_subclass_proc` 的 `ime_composing(hwnd)` 保护（代码实现，未用真实 IME 复测）。
4. **发送按钮未单独点击**：底部追问发送经 Enter 实测；发送按钮与 Enter 共用同一提交事件（`Event::SelectionAskSubmit`），未单独点击复测。
5. **高 DPI**：本次 VM 为 96 DPI；新结果卡 / 工具条在 150% 等高 DPI 下未重新截图验收（布局按 `dpi` 缩放实现）。
6. **前端忙提示 toast**：面板忙时壳侧 `ai_busy` guard 已实测（卡片保留输入 + 行内错误）；前端 toast「正在生成中，请先停止当前回复」沿用 006b 逻辑，本次未再截到。
7. **长内容滚动 / 极长卡片**：未专门压测超过 560 高的长结果滚动；卡片按最大高 560 夹紧并绘制滚动条（实现）。
8. UIA 兼容仍仅实测记事本；Office / VS Code / 终端等受 ISSUE-0019 约束。
