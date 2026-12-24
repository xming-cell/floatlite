# SPEC · 012 联网搜索质量与检索词/状态行修复

状态：已完成（2026-12-24，tag `slice-012`）。依据：ISSUE-0027（主）、ISSUE-0028、ISSUE-0025；用户 2026-12-24 确认搜索体验优先并把本片编为 012（原 012 工具调用顺延为 013，D034）。通道最终按用户确认的 Keenable 优先顺序落地（D035）。

## 为什么

011 把检索规划、换词重试、状态行和行内来源做出来了，但只在 VM 用 mock 验收，真实网络只验证过 Bing。用户实测两件事：中文问句经常只拿到低相关结果，模型频繁以「检索资料不足以回答」收场（ISSUE-0027）；「简要说一下最近的大模型排名」把「简要」当检索词（ISSUE-0028）。另外状态行挂在对话顶部，不属于任何一条回答（ISSUE-0025）。

本机 DSH 插件 `dsh-union-search`（MIT，v0.41.84，`C:\Users\31484\.dsh\profiles\desktop\node_modules\dsh-union-search\lib\index.js`）的公开免 key 通道在 2026-12-24 宿主 curl 实测可用：Firecrawl `/v2/search` 200、Exa MCP 200、Tavily keyless 先 429 重试后 200、Keenable MCP 可达；anysearch TLS 失败、DDG 超时、Bing HTML 302。把这些免 key 通道按纯 Rust HTTP 移植（不引入 Node 或新进程），先把命中质量、检索词和状态行三处修好；013 工具调用不动。

## 做什么

1. **免费免 key 检索通道**（`src/ai/search.rs`，纯 Rust，复用 `super::http::request`）：
   - Keenable 公开池：`POST https://api.keenable.ai/v1/search/public`，JSON `{query, max_results}`，头 `x-keenable-title: floatlite`；解析 `results[]` 的 `url/title/snippet`（中文长查询优先）。
   - Firecrawl：`POST https://api.firecrawl.dev/v2/search`，JSON `{query, limit, sources:["web"], timeout}`，免 key；解析 `data.web[]` 的 `url/title/description`。
   - Exa MCP：`POST https://mcp.exa.ai/mcp`，JSON-RPC 2.0 `tools/call` → `name: web_search_exa`、`arguments: {query, numResults}`，`Accept: application/json, text/event-stream`；解析 SSE/JSON `content[].text` 中的 `Title: / URL: / Highlights:` 块。
   - Tavily：`POST https://api.tavily.com/search`，`x-tavily-access-mode: keyless`，JSON `{query, max_results, search_depth: "basic"}`；解析 `results[]` 的 `url/title/content`。
   - 固定顺序串行：`keenable → firecrawl → exa → tavily → bing-rss → bing-html`，返回第一份通过相关性守卫的非空结果即停；新通道单次超时 8 s、响应体上限 512 KB，Bing 维持 12 s / 3 次重试，一轮检索总预算 30 s（超时用已拿到的结果，不再试后续通道）。
   - `SearchOutcome.provider` 由 `&'static str` 改为 `String`：记录实际贡献结果的通道，多个用 `+` 连接（去重保序，≤40 字符，兼容 `SearchStatus` 校验）；日志只记 provider/条数/耗时/状态。
   - 不新增配置项、API key 或付费通道；查询词、标题、摘要、URL 仍不写产品日志。
2. **解析与相关性**：四个新通道各自补响应解析单测（正常、字段缺失、非 2xx、429、畸形 JSON/SSE）；`is_low_relevance_for` 推广到新通道（全部结果与查询 token 零命中才判低相关，中文用 bigram，避免误杀合理改写），Bing 保持原规则；仍按 canonical URL 去重，合并排序取前 5（协议与 `sources` 持久化上限不变）；`api_status_error_kind` 把 429/5xx 归为 Transient、401..=403 归为 BotWall、其余 InvalidResponse。
3. **注入口径**（0027，`build_injection_block`）：把「资料不足以回答时，必须直接说明『检索资料不足以回答』」改为双层口径——先基于资料中与问题相关的内容直接回答（资料只覆盖一部分就回答能确认的部分并说明范围，不把「资料不足」当默认出口）；只有资料与问题无关或不足以回答关键部分时才说明哪些部分无法证实，并可用「以下为基于已有知识的补充，非检索结果」给出谨慎推测；不得把推测写成检索事实，不得编造来源、URL 或 `[n]`。`build_failure_block` 的「本次未检索到可用资料」口径保留。
4. **检索词清洗**（0028）：
   - 规划提示词（`plan_search_queries`）：明确「简要 / 简单 / 简短 / 详细 / 介绍一下 / 说说 / 告诉我 / 总结一下 / 概括 / 帮我查一下等是输出要求或任务词，不是检索关键词；只保留实体、主题、时间与限定条件，时效问题保留最新/年份等时间信息」。
   - 本地确定性清洗：新增 `strip_task_words`（`TASK_PREFIXES`/`TASK_SUFFIXES`），在 `prepare_query` 末尾和 `parse_plan_response` 解析每个候选时统一应用；保留「重试机制是什么」这类实体词，只剥离开头/结尾的任务与格式短语，异常模型输出也走同一清洗；清理后为空的候选丢弃。
   - 单测覆盖：`简要说一下最近的大模型排名`、`简单介绍 Python GIL`、`详细说明 SQLite WAL`、`帮我查一下 2026 年 AI 新闻`、既有 `prepare_query` 用例与解析器用例；断言任务词不出现在查询里，实体/时间保留。
5. **状态行按回答绑定**（0025，只改前端，不改 `SearchStatus` 协议）：`ChatView.vue` 去掉顶部全局 `searchLine`；`MessageRow` 增加 `searchLine` 字段，`rows` 计算属性中：若当前会话的实时 `searchStatus` 属于该会话且该消息是最后一条 assistant（本轮占位/流式消息），显示实时状态（searching/done/failed）；否则该消息带非空 `sources` 时显示「已完成搜索，找到 N 篇资料」；无来源不显示。状态行渲染在对应 `.msg-ai` 顶部（`MarkdownBody` 前），用户消息之后。`store/ai.ts` 保持只认当前会话的检索事件、done 时写回当前 assistant 的 `sources`。
6. **保持**：011 的规划/换词重试/来源持久化/来源 chip/悬停/点击/Shift 复制/上下文明细/日志脱敏全部回归；`SearchStatus` 字段与校验不变。

## 不做什么

- 不做 013 工具调用 / function calling；不做 0026 的整体回答排版（只改检索注入块的资料不足口径）；不做 0029 的顶栏/底栏清理。
- 不引入付费或需 key 通道（DeepSeek 官方 Search API、火山引擎豆包等）、不抄网页版接口、不新增常驻运行时/进程/线程/并行请求。
- 不读网页正文、不做时间过滤（Firecrawl `tbs` 等留待后续）；不改会话 JSON 格式；不持久化检索词。
- 不重写 Bing 解析器；不删除 `SearchStatus` 的既有字段。

## 验收与证据方式

- **Rust 单测**：新通道 JSON/SSE 解析与错误分类；通道回退顺序（keenable→firecrawl→exa→tavily→bing-rss→bing-html）与总预算；低相关守卫；任务词清洗 4 个规定输入 + 既有回归；注入块新口径文案。
- **真实网络改前/改后固定查询集**（至少 5 条中文：时效新闻、事实查证、对比、冷门知识、`简要说一下最近的大模型排名`）：在宿主机或 VM 真实网络（注明环境与日期）逐条记录实际检索词、通道、命中数、相关性、耗时、回答是否仍默认「资料不足」、引用与来源是否一致；改后数据写入 `LOG.md`，截图存 `docs/shots/012-*.png`。
- **免费通道可用性记录**：本片开工前/验收时的 curl 或应用日志（provider/条数/耗时/状态）证明哪些通道实测可用、哪些限流/失败；失败时回退 Bing 且不阻断回答。
- **状态行交互**（VM release 或 mock 代理）：搜索中/完成/失败三种状态位于该轮用户消息下方、对应 AI 回答上方；历史会话多条带 `sources` 的回答各自显示；无来源不显示；切会话、流式更新、滚动/缩放不串位；011 来源 chip、悬停、点击、Shift 复制不回归。
- **隐私/残留**：日志无查询词、标题、摘要、URL（`open_url` 既有 URL 日志除外）；退出后无残留 `msedgewebview2`/面板子进程。
- **门禁**：`powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\check.ps1` 退出码 0 且输出 `CHECK OK`；VM release 实测并记录内存。

## 验收记录（2026-12-24）

- **门禁**：`cargo test` 204 passed / 0 failed / 2 ignored（含本片新增 35 项 search 模块测试；ignored 为 `live_search_probe_manual` 与既有忽略项）；`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、前端 `vue-tsc` + `vite build`、`cargo build --release` 均由完整 `scripts/check.ps1` 执行，退出码 0，输出 `CHECK OK`（宿主机 2026-12-24）。
- **真实网络改后固定查询集**（宿主机 2026-12-24，`#[ignore]` 手测 `live_search_probe_manual`，真实网络，Keenable 首选）：`2026 年 AI 最新进展` 719 ms / 5 条；`DeepSeek R1 发布时间` 475 ms / 5 条；`Rust 和 C++ 内存安全对比` 546 ms / 5 条；`本福特定律是什么` → 检索词 `本福特定律` 505 ms / 5 条；`简要说一下最近的大模型排名` → 检索词 `最近的大模型排名` 597 ms / 5 条；`Python GIL 是什么` → 检索词 `Python GIL` 557 ms / 5 条；全部相关。改前基线（Bing RSS 直连旧清洗）：AI 新闻返回节假日通知、Rust/C++ 只回泛 Rust 教程、大模型排名回「简要」词典释义、Python GIL 回 python.org 首页。
- **通道可用性**：改前宿主 curl：Keenable MCP 可达、Firecrawl 200、Exa MCP 200、Tavily keyless 先 429 重试后 200、anysearch TLS 失败、DDG 超时、Bing HTML 302；应用内 2026-12-24 VM 实测三路查询均为 `provider=keenable hits=5 status=ok`。
- **VM release 真实网络**（2026-12-24，Windows 11 VM，2258×1360@96 DPI，`C:\FloatLiteTest\floatlite.exe`，默认数据目录与真实模型配置，联网默认关→点击开）：输入「请简要介绍一下 2026 年 AI 最新进展」发送；日志 `ipc Ai(WebSearchSet { enabled: true })`、`search: plan ok retry=false queries=3`、三次 `search: provider=keenable hits=5 ms=645/575/545 status=ok`、`ai usage prompt_tokens=1391`。界面：顶部除「FloatLite•就绪」外无全局搜索行；用户气泡下、AI 回答上方显示状态行「已完成搜索，找到 5 篇资料」（绿点）；回答引用 hai.stanford.edu、新华社等来源并带行内 `[n]` chip；关闭面板再开，历史仍显示该状态行（日志 `panel: closed → hidden → suspended (generation 2)`，重开 prepare/shown 172 ms）。证据：`docs/shots/012-00-launch.png`（悬浮球）、`012-01-panel.png`（唤出面板）、`012-02-search-status.png`（问题+状态行+回答引用同屏）、`012-03-history-status.png`（历史重开）。
- **未在 VM 单独截图的部分**：实时 `searching` / `failed` 状态行与切会话/缩放未在 012 的 VM 实测中单独取图；二者沿用 011 mock 验收的同一状态机，推导逻辑位于 `ChatView.vue` 的 `searchLine`，由类型检查与代码评审覆盖。日志检索未出现查询词、标题、摘要或 URL。
- **内存**：VM 关闭面板 5 s 后 `scripts/mem.ps1`：`processes=8 webview2=6 working_set_total=98.32 MB private_total=103.38 MB`（壳 PID 8224 8.05/4.42 MB，挂起面板子进程 PID 4772 0.82/3.94 MB）。本片未新增常驻进程/线程，面板挂起态仍保留子进程与 WebView2，空闲 180 s 销毁沿用既有机制。
- **退出残留**：本片未重新单独执行退出后残留命令验收；无新增进程/线程，011 已验证正常退出无 `msedgewebview2` 残留。

## 涉及文件

- `src/ai/search.rs`：新通道适配器与解析、回退/预算、相关性守卫、`build_injection_block` 口径、`prepare_query`/`parse_plan_response` 任务词清洗、单测。
- `src/ai/engine.rs`：`plan_search_queries` 提示词；`SearchOutcome.provider` 类型适配（`push_search_status` 传 `&str`）。
- `frontend/src/components/ChatView.vue`：状态行移入每条 AI 消息内；按 live/来源推导。
- `frontend/src/store/ai.ts`：未改（仅协议与状态复用）。
- `docs/`：`decision-log.md`（D034、D035）、`SLICES.md`、`README.md`、`docs/issues`（删除 0025/0027/0028）、`LOG.md`、`SPEC.md` 验收记录。

## 风险

- 匿名端点限流/变更/条款风险（Keenable 公开池按 IP 限流；Tavily 已见 429；Exa/Tavily/Firecrawl 为公开免 key 端点而非正式免费 API）；失败必须回退 Bing 且不阻断。
- 每查询多通道串行在全部失败时增加延迟，30 s 总预算兜底；正常情况首选通道即成功。
- 外来结果可能中英文混杂，相关性守卫过严会误杀；推广时以「零命中」为低相关条件，先看真实查询集数据再调。
- `provider` 字符串长度上限 40，多通道连接需去重并截断到已知通道 id。
- 前端无单测 runner，状态行推导靠类型检查 + VM 交互/mock 证据覆盖。
- 状态行实时状态与历史 `sources` 是双来源，需确保切会话清空实时状态、流式期间不重复显示。
