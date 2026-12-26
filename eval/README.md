# eval · 搜索固定评测手册

> 本目录是 013b 起建立的**真实端点固定评测**；评测入口是 `src/ai/engine.rs` 里的 ignored 测试 `live_search_eval_manual`，不是产品运行时。
> 本文件记录**现行（013b）口径**与 **013c 的复测协议**；013c 的评测改动完成后同步更新这里，不另维护第二份说明。

## 1. 它回答什么、不回答什么

- 回答：在固定题集与同一模型下，`tools`（搜索 + `read_page`）相对 `search_only`（同代码关掉读页）与 `fixed`（旧固定管线）在答案命中、证据命中、引用与耗时上的差别；以及工具是否真的被调用。
- 不回答：真实用户查询质量、所有站点的抽取质量、付费通道或其它模型的表现、用户体验的整体满意度。
- 用户实测与 FloatLite AI 自评只用于提出假设（例如「搜索有提升但更慢」「自评说不完善」），**不作为通过/失败依据**。

## 2. 题集与模式

### 题集 `search-eval.json`

35 题，7 类各 5 题：`proper_noun`、`follow_up`、`fresh`、`english`、`needs_body`、`no_search`、`fallback`。

| 字段 | 含义 |
|---|---|
| `id` / `category` / `question` | 题号、类别、当前用户问句（`needs_body` 的 5 题带 `read_expected:true`） |
| `history`（可选） | 多轮前文（`role`、`content`、可选 `sources`），用于追问 |
| `answer_groups` | 答案断言：每个组至少命中一个词（小写子串），**所有组都命中**才算 `answer_hit` |
| `evidence_terms` | 来源语料（`title` + `snippet` + `url` 小写）中至少命中一个即 `evidence_hit`；为空则该项不适用 |
| `official_hosts` | 任一来源 URL 含该域名即 `official_hit`；**不参与 pass**，仅参考 |
| `citations_required` | 为 true 时，`sources` 非空且至少出现一个有效 `[n]` 才算 `citation_required_hit` |
| `no_tools_expected` | 为 true 时，`search_calls == 0 && read_calls == 0` 才算通过 |
| `fixed_only` | 只进 `fixed` 模式（5 题 `fallback`），`tools`/`search_only` 不跑 |

- 题集是**回归夹具**，不是可以对着答案调提示词的训练集。不要按模型输出改 `answer_groups` / `evidence_terms`。
- 时效题（诺奖、赛事等）的期望值要按官方来源核对日期；确需改正时写清官方依据与修改日期。不能拿模型的新回答直接改期望。
- 2026-12-26：fresh-01/02/03 的 `evidence_terms` 补中文同义词（诺贝尔 / 物理学 / 化学 / 文学）——中文来源标题常不含英文 `nobel/literature`，原词表会误判 evidence；旧报告（含 v1/v3 表）是旧词表口径，跨口径比较时需按新词表重算或注明。答案断言未改。
- 追问题只带评测内写好的 `history`，不读写真实历史。

### 模式

| 模式 | 允许工具 | 允许读页 | 候选范围 | 用途 |
|---|---|---|---|---|
| `tools` | 是 | 是 | 30 题（不含 5 个 `fixed_only`） | 013b 起的搜索 + `read_page` 工具循环 |
| `search_only` | 是 | 否 | 同 30 题 | 同代码关掉读页的对照，看 `read_page` 本身带来什么 |
| `fixed` | 否 | 否 | 35 题 | 旧固定管线对照（仍挂新版检索层） |

- `search_only` **不是** 013a 的发布包，`fixed` 也不是旧 release；它们只是同一代码下关开关 / 走旧管线的对照。
- 要声称「相比 013a 发布版」提升或变慢，需另外把同题集/harness 移植到 `slice-013a` 的 worktree 上补跑（013a 当时没有这套 harness，不在 013c 默认范围），并注明模型、端点、日期；不能拿上表两行当 013a 实测。

## 3. 运行

> 前置：Windows、仓库根目录、PATH 里有 cargo；本机已配置可用的真实 AI 配置与凭据（测试直接读本机真实配置，不发日志），可访问外网。
> **会消耗真实 API 额度**：全量 95 次调用，2026-12-25 上次约 640 s。先想清楚跑哪一个子集。测试使用系统临时目录下的 `floatlite-live-eval-*` 历史目录并在结束时删除，不碰真实历史；只写本目录的报告文件。

### 全量（tools + search_only + fixed）

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
Remove-Item Env:FLOATLITE_EVAL_MODES -ErrorAction SilentlyContinue
Remove-Item Env:FLOATLITE_EVAL_FILTER -ErrorAction SilentlyContinue
cargo test --lib live_search_eval_manual -- --ignored --nocapture
```

产物：`eval/search-eval-report.json`（全量才写这里），并覆盖上一次同名报告；**跑完先另存副本**。

### 定向子集（更快，写 partial）

```powershell
$env:FLOATLITE_EVAL_MODES = "tools,search_only"     # 逗号分隔；不设则三种
$env:FLOATLITE_EVAL_FILTER = "body-01,body-02,body-04,english-03,fresh-03,fresh-04,proper-01"
cargo test --lib live_search_eval_manual -- --ignored --nocapture
```

- `FLOATLITE_EVAL_FILTER` 的项匹配 **题号或类别名（精确、不区分大小写）**，例如 `needs_body,fresh,english` 或题号列表；多个项为 OR。
- 只选部分模式或只选部分题时，报告写 `eval/search-eval-report.partial.json`，**不会**覆盖全量报告；同样要在下一次运行前另存。
- 子集报告只用于定位和迭代，不能和全量数字混比；汇报时写清题号 / 模式范围。

## 4. 现行报告怎么读（013c v2，2026-12-26 起）

- **v1 报告**（[013b-baseline-v1.json](runs/013c/013b-baseline-v1.json)）只含旧字段与平均聚合；旧数字「21/30 vs 27/30、11.29 s vs 5.88 s」受缓存/模式顺序污染，**不能与 v2 直接比较**，只作历史线索。v1 的字段为 `mode, id, category, state, answer_hit, evidence_hit, official_hit, citations_total, citations_valid, citation_required_hit, search_calls, read_calls, rounds, read_required_hit, no_tools_required_hit, sources, ms, attempts, pass, error`。
- v2 顶层：`version: 2`、`generated_at_ms`、`model`、`run`（`modes`、`cache_isolation`、`mode_order`）、`modes.{mode}.{total,by_category}`、`cases`。
- 每个 case 在旧字段之外新增：
  - `answer`（≤4000 字）、`answer_truncated`、`sources_detail[]`（按 [n] 顺序，title ≤200 / url ≤500 / snippet ≤300 字）；
  - `tool_trace[]`：每次 search / read_page 调用的 `tool, ok, ms, kind, reason, cached`（不含查询、URL、正文）；
  - `read_ok`（read_page 返回 Ok 的次数）、`read_failed`（返回 Err，含超时）、`read_timeouts`（Err 中 Timeout）、`read_cache_hits`、`read_success_required_hit`（tools 且 read_expected 的题：read_ok > 0）；
  - `search_errors`、`search_cache_hits`（命中的**查询条数**，从日志计数）、`search_ms`、`read_ms`、`model_ms`（`ms - search_ms - read_ms`，是残值；含模型时间、harness 与状态处理，不是纯模型耗时）。
- bucket（`total` / `by_category`）新增：`p50_ms`、`p95_ms`（nearest-rank；n=4 时 p50 取第 2 个、p95 取最大值，小样本只作观察）、`avg_search_ms`、`avg_read_ms`、`avg_model_ms`、`read_ok`、`read_timeouts`、`read_failed`、`read_cache_hits`、`read_success_hit` / \`read_success_cases`、`search_errors`、`search_cache_hits`。
- `pass` 公式未变（[engine.rs](../src/ai/engine.rs)）：`state == "done" && answer_hit && citation_required_hit && evidence_hit && read_required_hit && no_tools_required_hit`。不适用的项为 `None`；`read_required_hit` 只要求 `read_calls > 0`（只在 tools 且 read_expected 题生效），**不要求读成功**，新 `read_success_required_hit` 不在 pass 内。它仍混质量与流程，只作总览。
- 指标口径不变：`citations_valid / citations_total` 只统计数字 `[n]` 且 `n` 在 `1..=sources.len()` 内，100% 仅表示没有越界编号；`citation_required_hit` 只要求 sources 非空且有至少一个有效编号。`answer_hit` 是小写子串粗筛；`evidence_hit` 看 sources 的 title/snippet/url 语料；`official_hit` 不参与 pass。均不能替代人工核对答案原文。
- `read_ok` 只说明页面返回成功（不保证 `find` 命中关键词）；`read_failed` 是返回 Err 的调用数（含超时）。是否引用摘要之外的关键事实仍需读 `answer` 与 `tool_trace` 人工核对。
- `attempts`：state=error 时 harness 等 5 秒重试一次；**当前只保留最后一次 attempt 的 ms/trace**，attempts=2 时首次失败与耗时只在日志里，报告不是完整运行成本。基线先确认 attempts 全为 1，否则回看日志。
- `sources` 来源列表取最近一次 `search_status done`；`WorkerEvent::Reset` 只清流式正文、**不清 sources**（与前端 `delta_reset` 一致，`frontend/src/store/ai.ts`）。2026-12-26 修复：此前 harness 在 Reset 时误清 sources，会让工具回退后的答案带 [n] 而报告 `sources=0`；修复后的 v3 全量 95 例 citations 全部有效（177/177、181/181）。
- 缓存/顺序（2026-12-26 已修）：每个 attempt 前调用 `search::clear_query_cache()` 与 `web_page::clear_cache()`，并按 case index 旋转所选模式顺序（case 0：tools→search_only→fixed；case 1：search_only→fixed→tools；…），`run` 元数据会写明。缓存命中应只来自同一题同一 attempt 内的重复查询；若见跨题缓存异常，按 bug 处理。
- `ms` 是整题墙钟；p50/p95 从逐题 ms 算 nearest-rank。每类只有 5 题，单次全量只能描述样本；结论要写观察值、重复次数、区间。

## 5. 013c 复测协议

### 5.1 三类指标分开报，不用一个 pass 混着谈

- **质量**：`answer_hit`、`evidence_hit`、`citation_required_hit`、`citations_valid/total`、`official_hit`（参考）；必要时人工核对答案原文与关键事实。
- **流程合规**：需要搜索的题 `search_calls>0`；`read_expected` 题 `read_calls>0` 且**读成功**；`no_tools_expected` 题 `search_calls==0 && read_calls==0`；越界的 `[n]` 为 0。
- **效率与稳定**：整题耗时的均值 / p50 / p95、阶段耗时（搜索 / 读页 / 模型轮次）、`search_calls`/`read_calls`/`rounds`、读页超时与失败率、`state` 非 done 数、DSML 回退次数。
- 聚合 `pass` 只作总览：它混了质量与流程（例如 tools 的读页要求只对 tools 生效），阈值与结论以分项指标 + 人工核对为准；`read_expected` 仅要求调用过，不代表该读的值或读成功。

### 5.2 每次实验的固定顺序

1. **冻结基线（先隔离缓存/顺序）**：v2 已实现每个 attempt 前清查询/页面缓存、按 case 旋转模式顺序并在 `run` 中记录；先跑一轮全量，保存报告（记录模型名、端点、日期、题集版本）；需要重复的题 / 类再跑定向重复并另存。基线数字只来自同一模型与同一口径。
2. **一次只改一类**（提示词 / 预算 / 读页抽取）。每改一类：先跑相关定向题（两对比模式，各至少 3 次）；达预期再做一次全量；没达预期就撤或改，记录失败原因。不要一次叠几项变化后把结果算给其中一项。3 次只是探索性下限；p95 在这么小的样本下不稳定，结论要给逐题配对与区间，不能拿 3 次 p95 当稳定分位数。
3. **同批对照**：每次对比都在同一次运行里包含 `tools` 与 `search_only`（必要时 `fixed`），不要让旧报告和今天的新报告直接做差。
4. **泛化抽查**：改动定了以后，用未参与调参的新公开问题做少量抽查，只作旁证，不混入 35 题固定集数字，也不拿它改固定集期望。
5. **归档**：每次报告另存到 `eval/runs/013c/YYYYMMDD-HHMM-<label>.json`（全量 / partial 都保存），`LOG.md` 只写结论与指向，不重复粘贴全部 JSON。`eval/search-eval-report.partial.json` 是临时产物，不要留着当成基线。

### 5.3 单次实验的记账格式（写进 013c 验收记录）

```
日期 / 模型 / 端点： | 题集 / 模式： | 改动： | 次数：
指标行：pass | answer_hit | evidence_hit | citation_required_hit | citations_valid/total | read 调/成功 | 零搜索题 | 平均 / p50 / p95 ms | 读页超时 | 错误
另存路径：eval/runs/013c/… | 结论 / 下一步：
```

### 5.4 看失败时的顺序（防止归错因）

1. 先看 `state` / `error`：超时、网络失败、协议失败先归为运行失败，别当答案质量问题；必要时重跑确认是否偶发。
2. `citations_required` 且 `search_calls == 0` → **该搜不搜**（凭记忆答）；看原文确认是判断失误还是提示词规则冲突。
3. `read_expected` 且 `read_calls == 0` → **该读不读**；若是读失败（超时 / 抽取失败）则归读页问题，不是模型没读。
4. `answer_hit == true` 但 `evidence_hit == false` → 答案对但来源没撑住：检索没召回、读页没拿到关键句、或来源排名差；看是否读了正文、`find` 用了什么。
5. `answer_hit == false` 且 `evidence_hit == true` → 证据有了没用好（阅读理解 / 引用 / 断言过严），先核对答案原文再判断。
6. 耗时高：先分模型轮次、搜索、读页，别把长尾失败读页算成检索通道变慢。

### 5.5 013c 已补上的测量（2026-12-26，v2）与遗留

- 逐题保存**答案原文**（≤4000 字，含实际 `[n]` 引用）与最终来源（title/url/snippet 截断），供人工核对；只存公开题目的模型回答。
- 读页结果：`read_ok` / `read_timeouts` / `read_failed` / `read_cache_hits` 与每次调用的 `tool_trace`（成功 / 超时 / 抽取失败 / 被拦截等 kind）；`read_success_required_hit` 只看是否至少一次 Ok，**还没有记录 `PageResult.matched`、正文长度，也不自动判断「答案引用了摘要之外的关键事实」**——后者读 `answer` 人工核对。
- 阶段耗时：`search_ms` / `read_ms` / `model_ms`（残值，含模型、harness 与状态处理，不是纯模型耗时）与 p50/p95、均值；rounds 仍来自日志解析。
- 缓存隔离：每个 attempt 前清 `QUERY_CACHE` 与页面缓存，按 case index 旋转模式顺序；`run` 元数据记录方式；搜索缓存命中数来自日志中的 query-cache 行（是查询条数，不是结果数），读页缓存命中来自 `PageResult.cached`。
- 多次运行仍由外部多次运行 + 报告副本归档；harness 内部不重复（`attempts` 只表示 state=error 的自动重试，且只保留最后一次 attempt 的耗时，见 §4）。
- 评分口径任何调整（例如答案断言改同义词）都先写下理由，再同时作用于基线与新结果，不能中途只给某一方放宽。

## 6. 保密与提交

- 只用**公开构造的评测题与公开 URL**；真实用户的提问、历史、截图、日志不要进题集或报告。评测报告可以含公开题面、模型最终回答与聚合数字，但提交前仍检查一遍。
- 不写 API key、端点令牌、本机配置文件内容；报告里的 `model` 是模型名，不是密钥。测试日志沿用「不记问题 / 检索词 / URL / 正文」的规则（评测 harness 自己另存公开题的答案除外）。
- `eval/runs/` 只留要引用的几份报告；临时 partial、无关截图与临时历史目录不要提交。`/target/` 等已在 `.gitignore`，partial 报告不在忽略列表里，跑完要么归档要么清掉。
- Copilot 产出（见 [SLICES/013c.md](../SLICES/013c.md) 的「本机 Copilot」节）标为「辅助，非验收证据」，不写进 pass/fail 结论，不把仓库或真实数据发给它。
