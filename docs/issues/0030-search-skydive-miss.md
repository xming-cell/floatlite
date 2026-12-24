# 0030 · 联网搜索对新兴/专有名词（如 Skydive）仍搜不到

- 状态：open
- 来源：用户反馈 2026-12-24
- 关联切片：013a（D036）
- 严重度：高

## 现象

用户反馈「产品联网搜索能力还是太差了，前几天的 skydive 都搜不到」。据用户此前（0026 样例）的上下文，Skydive 是 OpenAI 最近新出的电脑控制工具；但本次反馈的原始查询、日期和完整关键词尚未提供。

## 复现 / 证据

- 环境（版本、构建类型、DPI、时间）：2026-12-24，用户截图（741×1033）；联网搜索开启。
- 步骤：截图中提问「帮我去网上找一下，OpenAI最近新出的电脑控制工具是什么」；另据用户口述，前几天查询「skydive」没有搜到。
- 实际结果：截图显示「已完成搜索，找到 5 篇资料」，回答引用 OpenAI 文档，提到 `ComputerToolset`/`BrowserToolset`；但用户认为检索能力仍差，专有名词 Skydive 的查询未能找到对应资料。
- 期望结果：新兴/专有名词（如 Skydive）及产品名能被检索到并给出有依据的回答；若确实无法确认，应说明缺口而非只给泛化内容。
- 日志 / 截图 / 测量数据：截图见用户 2026-12-24 会话；缺该查询的检索词、`provider`、命中数、耗时和相关性记录，根因未确认。

## 当前处理

2026-12-24 晚补到复现证据与初步定位（尚未修复，切片待定）：

- 复现（本机会话 `1a2a62d73d525d80.json`，2026-12-24 11:52；日志同时段）：
  - 用户问「帮我去网上找一下，OpenAI最近新出的电脑控制工具是什么」：`search: plan ok retry=false queries=3`，随后 Keenable 连续 3 次 `hits=5 status=ok`；最终 sources 全为泛化的 `Computer use | OpenAI API` / `Operator` / `Computer Use | ChatGPT Learn`，回答未提 Skydive。
  - 用户追问「skydive呢」（8 字）：`search: plan ok retry=false queries=0`（规划未产出，回退本地清洗），Keenable `hits=5 status=ok`；sources 为 `Skydiving | History...`、`Your First Skydive | USPA` 等跳伞运动页，回答成跳伞。
- 通道实测（2026-12-24 21:30 主机同端点，未走应用）：
  - Keenable 对原始中文问句 `OpenAI最近新出的电脑控制工具` 与 `OpenAI 电脑控制工具` 均以 `认识 Skydive` 为首条；对裸词 `skydive` 返回跳伞运动。
  - `Skydive OpenAI` 在 Keenable / Firecrawl / Bing RSS 均命中 Skydive 相关页（OpenAI 官网 `Meet Skydive`、`OpenAI 刚发布的 Skydive 是什么` 等）；Exa 本轮提示匿名限流，Tavily keyless 429。
  - 说明：名称写对时免 key 通道已能命中；失败主要发生在**检索词形成与判定**，不是通道完全没收录。
- 初步定位（待修复切片验证）：
  1. `plan_search_queries` 产出的 3 条查询替换了原始问句，规划模型（同聊天模型、`temperature:0`、`max_tokens:120`，知识截止早于新工具）不知道新专有名词 Skydive，只能改写成泛化的 OpenAI computer use 查询，结果全是旧文档；原始问句本可命中却未被搜索。
  2. 追问「skydive呢」规划失败（`queries=0`）后回退 `prepare_query`，只保留当前短消息、丢掉上文「OpenAI 电脑控制工具」上下文，于是搜成跳伞。
  3. 相关性守卫对新通道只要求任意 token / bigram 命中（`has_query_overlap`），跳伞页含 `skydive` 即视为相关；`search_within` 取首个通过守卫的通道即停，不会换通道或换词；`search_with_retry` 只在 LowRelevance/InvalidResponse 时重试。
  4. 单轮检索：只看标题 + 600 字摘要，不读正文、不根据已命中内容生成第二轮查询，也不对「最近/最新」做时间过滤；`merge_and_rank` 的中文打分按空白切词、无 bigram，长中文查询几乎不加分，排序主要保留 provider 顺序。
- 2026-12-24 决策更新（D036）：用户确认采用最终形态——模型工具循环（`web_search` / `read_page`）+ 并发多源检索 + 按需读正文 + 时间过滤 + 引用核验；原 A/B/C 过渡方案不再单独实施，本 issue 并入 `SLICES/013a.md` 作为验收用例。

## 验收 / 关闭条件

- 固定查询集（至少包含 `Skydive OpenAI`、`OpenAI 电脑控制工具 Skydive`、带任务词的 `帮我查一下 Skydive`，以及「OpenAI最近新出的电脑控制工具是什么」→「skydive呢」两轮追问）在真实网络可复验：记录通道、命中数、耗时、来源相关性、回答是否准确引用或明确说明无法证实（查询内容不写日志）。
- 原始问句一路保留、追问携带上下文、专名不被泛化；模型无工具支持时固定管线也能命中；不得编造来源、URL 或 `[n]`。
- `check.ps1` → `CHECK OK`；回归既有中文查询与任务词清洗用例；新增证据写入 `LOG.md`，截图存 `docs/shots/`。

## 处理记录

- 2026-12-24：用户反馈并要求新增问题；建档，待补原始查询与检索日志。
- 2026-12-24：用户确认 D036 最终形态，本 issue 并入 013a（工具循环与搜索工具化）；待 013a 验收后按约定删除本 issue 并记 LOG。
