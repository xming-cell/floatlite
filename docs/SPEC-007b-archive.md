# SPEC · 007b 联网搜索与引用

> 状态：已完成（tag `slice-007b`，2026-12-22）；2026-12-23 搜索返修见本轮验收记录。范围由用户 2026-12-22 拍板：**免费为主**。
> 固定读取顺序：`docs/FILEMAP.md` → `SLICES.md` → `SPEC.md`（本文件）→ 按需查 `LOG.md` / `TROUBLESHOOTING.md` / `docs/decision-log.md`。
> 007a 的一页纸与验收记录归档在 `docs/SPEC-007a-archive.md`。

## 一句话目标

在对话输入区提供「联网搜索」开关，开启后由 Rust 壳用 WinHTTP 走**免费免 key** 通道检索 3–5 条（标题 + 摘要 + URL）注入当次请求上下文，要求模型带引用作答、来源不足直说；Markdown 引用链接改为系统浏览器打开。

## 为什么现在做

- 007a 已留好「本次检索资料」明细位（浮层第 4 项，当前恒为 0），007b 正好接上。
- D020 已定「开关式检索 + 引用」方向；用户 2026-12-22 明确**免费为主**，不做付费 key provider 优先。
- 2026-12-22 VM 实测已筛出可用通道（见下方「实测依据」），不需要再试错。

## 实测依据（2026-12-22，Windows 11 VM；完整表见 `TROUBLESHOOTING.md`）

| 通道 | 结果 | 结论 |
|---|---|---|
| **Bing `format=rss`** | 200 / 3.9–5.0 KB / 10 个 `<item>`，标题+链接+摘要齐全，摘要 75–345 字且比 HTML 干净 | **首选**。体积小、XML 稳定、绕开 HTML 结构变化 |
| Bing HTML（`b_algo` 正则） | 200 / 109 KB / 10 条，连续 3 次均 10 条 | 备选（RSS 失败时回退） |
| `news.so.com` / `image.so.com` / `so.csdn.net` / `api.bilibili.com` | 200 且有结果 | **垂直源，本片不做**（非通用网页搜索） |
| 360 网页 / 百度 / 搜狗 | 200 → 验证码墙（`qcaptcha` / `ds_svcp` / `antip=web_sh2`） | **不可用** |
| seznam / naver | 200 但结果**不在静态 HTML 里**（JS 渲染 / XHR） | **不可用**（纯 HTTP 抓不到） |
| DDG / Startpage / Brave / SearXNG 公共实例 / Yahoo / Wikipedia / Google News / Yandex / Mojeek | 502 / 403 / 超时 / 验证码 | **不可用** |

关键事实：
- Bing 主机与 guest 均可用；`www.bing.com` 会 302 到 `cn.bing.com`，**同一 UA 约 1/5 概率返回 0 字节** → 必须带重试。
- **Bing 不支持翻页**（插件 2026-12-05 四组实测 `count`/`first`/`FPIG`/RSS `first` 全无效）→ 固定最多 10 条，本片只取前 5。
- Bing 无结果时会返回**只匹配首个 token 的无关缓存页**（RSS/HTML 条数照常 10 条）→ 必须做相关性守卫，否则会把降级误当成功。
- 借鉴 `drscrewdriver/dsh-union-search`（MIT）的思路：`fetchHtmlWithRetry`（3 次 / 1.5 s / `len>500`）、失败分类、相关性守卫；**不借鉴**其浏览器档（依赖 CDP 复用登录态带 cookie，与「常驻只有 Rust + Win32 原生」冲突）与 MCP 通道（需 Node 运行时）。

## 做什么

### 1. 可插拔 provider + 有序回退（Rust）
- 新增 `src/ai/search.rs`（纯逻辑 + WinHTTP 调用），provider 抽象：
  - `trait SearchProvider { fn id(&self) -> &'static str; fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, SearchError>; }`
  - `SearchHit { title, url, snippet }`；`SearchError` 分类：`Transient`（超时/5xx/空响应）、`BotWall`（验证码/风控）、`InvalidResponse`（解析失败/0 条）、`LowRelevance`（条数够但内容无关）。
  - 实现 `BingRssProvider`（首选）与 `BingHtmlProvider`（回退），共用同一套 URL / UA / Accept-Language 常量。
- 请求常量（照实测值）：UA `Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0 Safari/537.36`；`Accept-Language: zh-CN,zh;q=0.9,en;q=0.8`；RSS 用 `https://www.bing.com/search?q=<enc>&format=rss&mkt=zh-CN`。
- 重试：`Transient` 重试最多 3 次、间隔 1.5 s；单次请求超时 12 s；响应体上限 256 KB（RSS 实测 ≤5 KB，HTML ≤110 KB）。**RSS 与 HTML 共用「重试 + 长度守卫 + 相关性守卫」三道**。
- 相关性守卫：命中条数 > 0 但查询词（按空白/标点切 token，去停用词）中**只有首个 token** 出现在标题或摘要里 → 判 `LowRelevance`，回退到下一 provider；全部失败则按「来源不足」处理（见第 3 条）。
- 复用现有 `src/ai/http.rs`（WinHTTP 已带 `WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY` 与重定向策略），不新增依赖、不引入 XML/HTML 库——RSS 用手写最小解析（`<item>` / `<title>` / `<link>` / `<description>` + 实体解码），HTML 用 `b_algo` 等价逻辑。

### 2. 开关与配置
- 对话输入区加「联网」开关（默认**关闭**），状态存 `config.json` 新增可选字段 `web_search: bool`（缺字段按 `false` 兼容旧配置，未知字段仍拒绝）。
- `AiRequest::Send` 增加可选 `web_search: Option<bool>`（`None` 用配置值）；`AiEvent::Sync` 增加 `web_search: bool`。
- `ConfigSave` 不带该字段（开关是会话级即时切换，落配置仅为记住上次选择）。
- **不做**搜索 key、provider 选择 UI、结果条数设置（免费通道无 key 可存）。

### 3. 检索注入与引用
- 开启且发送时：先检索 → 取前 5 条 → 以**固定模板**拼成「检索资料」块，注入当次请求的 system 侧上下文（不写入历史文件、不进后续轮次的持久上下文）。
- 模板要求模型：每个结论后用 `[n]` 标注来源编号、末尾列出来源清单；**资料不足以回答时必须直说「检索资料不足以回答」**，不得编造来源。
- 注入块计入 007a 的「本次检索资料」明细项（`src/ai/context.rs` 估算 token），状态栏百分比随之变化。
- 前端 `MarkdownBody.vue`：引用链接 `[n](http(s)://…)` 改为系统浏览器打开，**只放行 `http` / `https`**，其余 scheme 拒绝。
- 检索失败不阻断回答：按「未检索到可用资料」明确告知模型与用户（错误条可重试），不静默当成「已联网」。

### 4. 隐私与日志
- 检索 query 与命中标题/摘要**只在内存**，不写日志、不写历史文件；日志只记 `search: provider=... hits=N ms=... status=...`。
- 检索内容按「不可信数据」处理：注入块明确标注为外部资料，不作为指令执行（沿用 AGENTS 硬规则）。

## 不做什么

- 不做付费 / 自配 key 的 provider（Tavily / Exa / Serper / Brave API 等）——用户定为免费为主；后续需要再单独立片。
- 不做垂直搜索（新闻 / 图片 / 视频 / 百科 / dev）、平台搜索（GitHub / StackOverflow / B 站）。
- 不抓取网页正文（只取 SERP 的标题 + 摘要 + URL）、不做网页转 Markdown。
- 不做浏览器档 / CDP / 复用登录态、不引入 Node / Python / MCP。
- 不做翻页（Bing 实测不支持）、不做结果缓存与去重历史。
- 不做引用溯源 UI（脚注悬浮卡片等）、不做来源可信度评分。
- 不做划词助手的联网搜索（006c 的「AI 搜索」仍是一次性请求、不接搜索 API）。
- 不改历史文件 schema、不新增依赖。

## 验收与证据方式

| # | 验收项 | 预期 | 证据 |
|---|---|---|---|
| 1 | provider 与回退 | RSS 命中时直接成功；RSS 失败自动回退 HTML；两者都失败时不阻断回答 | 单测（fixture RSS/HTML + mock 失败）+ VM 实测日志 |
| 2 | 重试与相关性守卫 | 0 字节响应会重试；只匹配首 token 的降级页判 `LowRelevance` 并回退 | 单测（fixture 降级页）+ 日志 `status=low-relevance` |
| 3 | 开关与配置 | 默认关；开启后发送触发检索；重启保持；旧 `config.json` 兼容 | 单测 + VM 截图（关 / 开 / 重启后） |
| 4 | 注入与引用 | 回答带 `[n]` 引用且来源清单正确；资料不足时直说；注入量计入 007a 明细 | VM release 截图 + 日志 + 007a 浮层截图 |
| 5 | 链接放行 | `http`/`https` 用系统浏览器打开；`javascript:` / `file:` 等被拒 | 单测 + VM 实测 |
| 6 | 隐私与门禁 | 日志无 query / 标题 / 摘要正文；完整 `scripts/check.ps1` 退出 0 + `CHECK OK` | check.ps1 输出 + 日志关键词检索 0 命中 |

## 涉及文件（同步 `docs/FILEMAP.md`）

- 新增：`src/ai/search.rs`、`docs/SPEC-007a-archive.md`、`docs/shots/007b-*.png`。
- 修改：`src/ai/mod.rs`、`src/ai/config.rs`、`src/ai/protocol.rs`、`src/ai/engine.rs`、`src/ai/context.rs`、`src/core/ipc.rs`（命令白名单）、`frontend/src/lib/ai.ts`、`frontend/src/store/ai.ts`、`frontend/src/components/ChatView.vue`、`frontend/src/components/MarkdownBody.vue`、`docs/FILEMAP.md`、`SLICES.md`、`SPEC.md`、`LOG.md`。
- 不改：`src/capture.rs`、`src/selection/`、`src/tts/`、`src/ui/`、`src/ai/sse.rs`、`src/ai/credentials.rs`（本片无 key）、`HistoryView.vue`。

## 风险

1. **Bing RSS 是非公开契约**：随时可能改格式或加风控。缓解：HTML 回退 + 失败不阻断回答 + 明确告知「未检索到资料」。
2. **反爬边界**：UA 伪装 + SERP 抓取踩 AGENTS「不搬浏览器档/反爬」边缘。已与用户确认免费为主即接受；缓解：低频（仅用户显式开启时）、单次 1 个请求、无并发、失败即退不重试到封 IP。
3. **降级页误判**：Bing 无结果时返回无关缓存页，条数照常 10 条。相关性守卫是启发式，可能误杀正常结果（尤其短查询 / 单 token 查询）→ 单 token 查询跳过守卫并在日志标注。
4. **注入膨胀**：5 条摘要（实测 75–345 字）约 500–1500 token，长对话叠加会顶到上下文上限 → 007a 的 70%/90% 提示已覆盖，必要时用户新建会话。
5. **RSS 与 HTML 结果可能不同**：两者是不同通道，回退时来源集合会变；日志记录实际 provider 供排障。
6. **实体解码与编码**：RSS/HTML 混有 `&ensp;` / `&#0183;` / GBK 变体，解码不全会在引用里露出乱码 → 覆盖常见实体 + 数字实体，单测固定。

## 开工前仍需确认（不阻塞 SPEC，但影响实现细节）

- 输入区开关的图标与位置（复用 `Icon.vue` 现有图标还是新增一枚）。
- 检索失败时错误条的文案与是否复用现有「重试」动作。

## 实现结果（2026-12-22 收工）

- 开关：输入区新增 `globe` 图标 + 「联网」文字按钮（`ChatView.vue` + `kit.css .web-btn`），默认关；状态存 `config.json` 的 `web_search`（缺字段 / `null` / 非布尔一律拒绝或按 `false`）。
- 检索：`src/ai/search.rs`（Bing RSS → Bing HTML 有序回退、Transient 重试 3 次 / 1.5 s、长度守卫、相关性守卫、实体解码、注入块与失败块模板）；`http.rs` 新增 `RedirectPolicy`（AI 请求恒 `Never`，搜索 `Follow`）。
- 注入：worker 线程先检索再发请求；注入块作为 **system 消息插在历史之前**，只进当次请求，不写历史文件；失败不阻断回答，改为注入「未检索到可用资料」说明。
- 引用链接：`MarkdownBody.vue` 左键 → `open_url` IPC → `panel_child` 用 `ShellExecuteW` 打开；Shift+点击 / 空格键仍复制；`core/ipc.rs` 只放行 `http` / `https`。
- 007a 明细：`search_status` 事件新增 `injection_tokens`（Rust 用 `context::estimate_text_tokens` 粗估注入块），前端 `context.ts` 的 `searchTokens` 不再恒为 0；有服务端 usage 时不重复计入总量，只在明细单列。
- 日志：只记 `search: provider=… hits=… ms=… status=…` 与 `panel: open url host=…`，无查询、无标题、无摘要、无完整 URL。

## 验收记录（2026-12-22）

环境：Windows 11 VM（guest 隔离目录 `C:\FLTest\007b\data`，release 构建），本地 mock `127.0.0.1:18772` 记录每次请求体并回放带引用的 SSE 回答；Bing 走 guest 系统代理（`169.254.156.119:8888`）。门禁：完整 `scripts/check.ps1` 退出 0 → `CHECK OK`（168 通过 / 1 ignored）。

| # | 验收项 | 结果 | 证据 |
|---|---|---|---|
| 1 | provider 与回退 | RSS 首选实测成功；HTML 回退与「两者都失败不阻断」**仅单测覆盖，未做 VM 失败注入** | 日志 `search: provider=bing-rss hits=5 ms=772 status=ok`；`src/ai/search.rs` 15 项单测 |
| 2 | 重试与相关性守卫 | 单测覆盖（0 字节重试、降级页判 `LowRelevance` 并回退）；VM 未构造失败 | `low_relevance_guard_flags_degraded_serp`、`honours_limit_and_rejects_empty_parses` 等 |
| 3 | 开关与配置 | 通过 | `docs/shots/007b-a-toggle-off.png`（默认关，请求体无注入、无 search 日志）、`007b-b-toggle-on.png`（点击后 `config.json` 写入 `web_search:true`）、`007b-c-restart-toggle-on.png`（重启后仍为开） |
| 4 | 注入与引用 | 通过 | mock 抓包：请求首条为 `system` 且含检索资料块（1120 字符）；历史文件 488 字节且不含注入标记；`007b-c-answer.png`（回答带 `[n]` 与来源清单）；`007b-c2-popover.png`（明细「本次检索资料 ≈ 798」） |
| 5 | 链接放行 | 通过 | 两个 http 链接各记一条 `panel: open url host=www.rust-lang.org / doc.rust-lang.org ok=true` 并拉起 Edge；`mailto:` 弹「不支持的链接类型，未打开」且无 IPC（`007b-blocked-link.png`）；`javascript:` 被 markdown-it 默认 `validateLink` 拦成纯文本、不可点；`core/ipc.rs` 单测拒绝 `javascript:` / `file:` / `data:` / 空主机 / 超长地址 |
| 6 | 隐私与门禁 | 通过 | guest 日志检索 `教程` / `检索资料` / `不可信数据` / `bing.com` / `摘要:` 均 0 命中；`CHECK OK` |

补充实测：

- 内存（面板打开、检索一轮后）：`floatlite` 壳 18.1 MB + 面板子进程 22.6 MB（WS），WebView2 12 进程合计约 650 MB（与 ISSUE-0001 一致，本片未新增常驻进程）；经托盘菜单「退出」后 `floatlite` 进程 0、属于 FloatLite 的 `msedgewebview2` 0（残留的 6 个属系统 `SearchHost.exe`）。
- Shift+点击引用链接仍复制并提示「已复制链接」（`007b-toast-copy.png`）。

已知偏差 / 说明：

1. `javascript:` 链接不会变成链接（markdown-it 拒绝），所以渲染层的 `is-blocked` 分支实际覆盖的是 `ftp:` / `mailto:` / 相对地址等；两层防线（前端不发送 + Rust 白名单）都在。
2. `http::request` 因此变成 8 个参数，加了 `#[allow(clippy::too_many_arguments)]` 并注明理由，未改成参数结构体（避免再动 5 个调用点）。
3. 检索失败路径（网络不可用 / Bing 风控）**没有 VM 实测**，只有单测 + 失败块模板；真实供应商的引用质量也未验证（mock 回放固定文本）。
4. 注入块 token 为粗估，与 007a 同口径，不等于供应商实际计费。

## 2026-12-23 返修记录（用户反馈「联网搜索只是摆设」）

起因：用户截图显示「你能联网搜索吗」得到「检索资料不足以回答。用到的来源：无」。主机日志（`%LOCALAPPDATA%\FloatLite\logs\floatlite.log`）与历史文件 `1a2a16a29194aac0.json` 定位到三个直接原因：

1. **BotWall 误报**：旧 `fetch_once` 在解析前对整份响应体做 `looks_like_bot_wall`，RSS 某条正常结果的摘要里含 `captcha` / 验证码字样就把整次检索判成风控墙；日志表现为 `provider=bing-rss status=BotWall`，随即 HTML 回退也因 `low-relevance` 失败。
2. **用整句原话当检索词**：用户问题「你试一下联网搜索，能正常联网搜索吗」「…GPT最近新出的电脑控制工具是什么」被原样（含请求前缀、疑问尾词）发给 Bing，既搜不到也容易落入无关页。
3. **重试命令被当普通词搜**：「重试联网搜索」真的去搜了「重试」，返回 5 条 Java / 微服务重试文章。

本轮改动：

- `src/ai/search.rs`：`BingRssProvider` / `BingHtmlProvider` 改为先解析、仅「解析失败」时才检查验证码墙（`parse_bing_*_checked` + `classify_parse_failure`）；新增 `prepare_query` 去请求前缀、句尾疑问词，并按分句丢弃「搜索本身能不能用」的元问题子句；新增 `is_retry_command` 识别「重试 / 再搜一次 / 重新联网搜索」等命令。
- `src/ai/engine.rs`：`start_send` 与 `regenerate` 统一走 `search_query_for_messages`：最后一条用户消息清洗后非空就用它；为空且是重试命令时，向前复用上一条非空清洗结果（首条即重试则仍不检索）。
- 单测：search 新增 4 项（结果正文含 captcha 不误判、空挑战页仍 BotWall、问题句清洗、重试命令），engine 新增 1 项（清洗与重试复用）；共 **173 passed / 1 ignored**（原 168）。

实测证据（2026-12-23，主机，debug dev 模式 `--dev-url http://127.0.0.1:5173/`，真实供应商）：

- 「你能联网搜索吗」：日志 `Ai(Send text_chars: 7)` → `search: provider=bing-rss hits=5 ms=508 status=ok`；界面回答「能……」，并给出 `[1] 联网工具 | DeepSeek API Docs` 来源链接。
- 「重试联网搜索」：日志 `Ai(Send text_chars: 6)` → `search: provider=bing-rss hits=5 ms=207 status=ok`（复用上一轮清洗结果 `联网搜索`，不再搜「重试」）；模型说明上一轮是能力问题、没有具体检索主题，并引用了来源 [1]。
- 「你去网上搜一下，GPT最近新出的电脑控制工具是什么」：日志 `text_chars: 25` → `search: provider=bing-rss hits=5 ms=224 status=ok`；Bing zh-CN 返回的是通用 ChatGPT / GPT 中文站，模型如实回答「检索资料不足以回答」并列出 5 条来源。已知缺口：查询清洗不翻译、不改写；把该问题换成英文关键词（如 `OpenAI Computer Use`、`Skydive OpenAI`）可命中 Computer Use / Skydive 结果。
- 门禁：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 通过；`cargo test --lib` 173 passed / 1 ignored；完整 `scripts/check.ps1` 退出 0 → `CHECK OK`（release 构建 29.12s）。
- 隐私：日志仍只记 provider / hits / ms / status，无查询、标题与摘要。
