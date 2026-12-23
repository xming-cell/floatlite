# SPEC · 011 搜索智能化、检索状态行与行内来源

> 状态：完成（2026-12-23，tag `slice-011`；分支 `slice-011` 已合并回 `main`）。本片是用户 2026-12-23 五项体验改进的第 4 项；范围取自 `SLICES.md` 011 行，不顺手扩片。

## 为什么

当前联网搜索直接用清洗后的整句问句去搜，中文长问句命中差；用户看不到搜索正在进行还是失败；引用只有裸 `[n]`，回答末尾还要求模型重复列来源，点不进、看不出是哪篇资料。用户希望：每轮用同模型先轻量规划 1–3 个核心查询（中英文），多路结果合并去重打分；低相关时换词重试一次；对话顶部有检索状态行；正文里的 `[n]` 直接变成可点的网站标题 chip，悬停看标题+摘要+URL，不再有末尾统一来源清单；来源元数据按 A 存进本地会话 JSON，不写日志、不存检索词。

## 做什么（只做这些）

1. **每轮一次轻量查询规划**：开联网搜索时，worker 在检索前用当前同一套模型配置（同一 `chat_url`/模型/密钥）发一次非流式、低预算请求（`stream:false`、`max_tokens` 小、温度 0），输入最近对话（最多最近 4 条消息，截断）+ 本地清洗出的检索词，输出 1–3 个核心查询（每行一个，中英文均可，每个 ≤80 字；提示词要求每行不超过 40 字，解析器截断上限 80 字）。解析失败、超时、HTTP 错误、空结果一律回退到本地 `prepare_query` 结果（只发 1 个查询）；规划请求不写入历史、不进入后续上下文。
2. **多路合并去重打分**：对规划出的每个查询串行调用现有 `search::search`（保留 Bing RSS→HTML 回退与相关性守卫）；合并命中后按规范化 URL 去重（小写 scheme/host、去 `www.`、去 fragment、去末尾 `/`、去 `utm_*`/`fbclid`/`gclid` 等追踪参数），按各 query 的 token 在标题（权重高）/摘要中的命中分打分，稳定排序取前 5。单 query 失败不中止其他 query；全部失败才判失败。
3. **低相关换词重试一次**：第一轮合并结果为空且失败原因是低相关（`LowRelevance`）或解析不到结果（`InvalidResponse`）时，不直接失败：用同模型再做一次规划（提示上一组查询未命中、要求换词、不重复旧词；预算仍很小），若规划失败则用本地换词（多 token 去掉首 token；单 token 追加「介绍」）。重试最多一次，重试仍失败走失败路径。
4. **检索状态事件**：`SearchStatus` 事件改为 `session_id, phase(searching|done|failed), provider, hits, elapsed_ms, injection_tokens, sources[{title,url,snippet}]`。worker 在检索开始发 `searching`；成功发 `done`（`sources` 为最终前 5 条），失败发 `failed`（`sources` 为空，`injection_tokens` 按失败说明块估算）。日志仍只记 provider/条数/耗时/状态/规划成功与否与查询个数，绝不记问题、检索词、命中标题/摘要/URL。
5. **对话顶部检索状态行**：当前会话有检索事件时显示在消息区上方：`正在搜索…` / `已完成搜索，找到 N 篇资料` / `检索失败，已按已有知识回答`。发新消息/重新生成/切会话时清掉旧状态；历史重新打开且最新 assistant 消息带非空 `sources` 时由 `sources.length` 推导显示「已完成搜索，找到 N 篇资料」。
6. **来源元数据落库（按 A）**：A 原文暂缺，按「来源元数据存本地会话 JSON」落为 **assistant 消息的可选 `sources` 数组**（严格 `{title,url,snippet}`，最多 5 条，标题 ≤200、摘要 ≤600、URL ≤2048 且仅 http/https）。只在 `sources` 非空时序列化该键；用户消息不得带 `sources`；旧会话无此键照常读取。主线程收到 `done` 时把 `sources` 挂到当前 assistant 消息，随完成保存；不新增文件、不存检索词、不写日志。
7. **行内来源 chip**：注入提示词改为只要求正文在结论后带 `[n]`、不要输出末尾来源清单/参考文献/链接；仍声明资料不可信、资料不足直说。前端 `MarkdownBody` 接收当前 assistant 消息的 `sources`，在正文（代码区/已有链接外的普通文本）把 `[n]`（n 有效）渲染为网站标题 chip：标题超过 14 个字符截断加 `…`；chip 的 hover title 为「标题\n摘要\nURL」，点击/Enter 用系统浏览器打开（复用 `open_url`），Shift+点击复制 URL。无效编号保持纯文本。去掉旧末尾统一来源清单的要求与展示；不改历史页/划词结果卡。
8. **不改**：不换搜索 provider、不引入新常驻依赖/进程/线程（规划与检索都在现有 `ai-chat` 线程内同步执行）；不改 007b 的 Bing 解析与 HTML 回退；不改上下文估算公式（检索注入量仍由 `searchStatus.injectionTokens` 计入）；不改图片/划词/工具调用（012）。

## 不做什么

- 不把规划/检索改成异步并行多请求；不做多 provider 轮询/付费搜索 API；不做结果页排序模型或抓取正文。
- 不改变 `search::prepare_query` 的现有清洗规则，不把检索词/查询写入日志、历史或配置文件。
- 不持久化 `phase/provider/elapsed_ms` 等搜索状态；失败/无来源的历史会话重开不显示状态行。
- 不做自定义 hover 浮层（用原生 title），不做 chip 在 markdown 代码块/链接内的特殊嵌套处理（自然跳过）。

## 验收与证据方式

- TDD：先补失败单测再实现。覆盖：查询规划响应解析（行/JSON 数组/编号/去重/上限，非法回退）、多路合并去重打分与 URL 规范化、低相关/空结果触发一次重试且最多一次、来源 JSON 严格校验与旧会话兼容（user 不得带 sources、非法 URL/超长/多余键拒绝）、`SearchStatus` 新事件编解码与非法值拒绝、注入提示词不再要求末尾来源清单且保留 `[n]`/不可信声明/资料不足声明。
- 最终 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、完整 `scripts/check.ps1` 退出 0 且输出 `CHECK OK`。
- 交互实测（Windows 11 VM 优先，release）：开启联网发中文问题 → 状态行先「正在搜索…」再「已完成搜索，找到 N 篇资料」；正文出现来源标题 chip（过长截断），hover 显示标题+摘要+URL，点击在浏览器打开，Shift+点击复制 URL；末尾无统一来源清单；重开历史仍显示状态行与行内 chip；关闭联网/新会话无状态行；日志无问题/检索词/标题/摘要/URL；会话 JSON 含 assistant `sources` 数组、无检索词；检索失败场景（可断网或用测试桩）显示失败状态行且回答仍生成；退出无残留进程。
- 内存：用 `scripts/mem.ps1` 记录面板打开/关闭，与 009 同 VM 记录对比（新增仅一次规划 HTTP，不新增常驻对象）。
- 证据截图存 `docs/shots/011-*.jpg`（压缩到可读大小），提交并打 tag `slice-011`。

## 涉及文件

- `src/ai/history.rs`：`Source` 模型、assistant `sources` 序列化/严格校验、`Message` 新字段。
- `src/ai/search.rs`：查询规划解析（纯函数）、多路合并/去重/打分、低相关重试辅助、注入提示词更新。
- `src/ai/engine.rs`：worker 内规划请求与重试、`SearchStatus` 新事件、主线程把 sources 挂到 assistant、全部 `Message` 构造点补 `sources`。
- `src/ai/protocol.rs`：`SearchStatus` 编解码/校验/Debug/测试。
- `frontend/src/lib/ai.ts`：`Source`、`Message.sources`、`SearchStatus` 事件类型。
- `frontend/src/lib/markdown.ts`：`[n]` 行内 chip 渲染、hover/点击数据。
- `frontend/src/components/MarkdownBody.vue`：接收 `sources`，chip 点击/键盘走现有 `openLink`/`copyLink`。
- `frontend/src/components/ChatView.vue`：顶部检索状态行、向 `MarkdownBody` 传 `sources`。
- `frontend/src/store/ai.ts` / `frontend/src/App.vue`：新事件处理、把 done 的 sources 挂到 assistant、样式。
- 文档：`SPEC.md` 验收记录、`LOG.md`、`SLICES.md`、`README.md`、`AGENTS.md`（如测试数/下一片）、`TROUBLESHOOTING.md`（新坑）。

## 风险

- 规划请求增加每轮延迟（一次小非流式请求）；用短超时（连接/发送/接收分别受限）、小 `max_tokens`、规划失败立即回退本地，不阻断回答。
- 模型可能不按格式输出；解析器容错（JSON 数组/编号/引号/空行），仍失败回退本地。
- 第二轮规划违反「每轮一次」字面？按「低相关换词重试一次」执行；仅在第一轮失败时发生，成功路径严格一次。
- `sources` 进入历史 JSON 会增大文件（最多 5 × 约 3KB）；仍远低于现有 2MB 内容上限；旧版本读取新会话会因未知键拒绝（无跨版本兼容要求，记录在 LOG）。
- 行内 `[n]` 可能被代码/链接/markdown 图片语法占用；规则只匹配独立 `[数字]` 且后不接 `(`/`[`，代码区天然不解析；错误编号保持原文。
- 实时/历史状态行来源不一：实时用 `search_status`，历史用最新 assistant `sources`；切换会话时清空，避免串会话。

## 验收记录（2026-12-23）

- **TDD / 单测**：先写失败测试（`cargo test` 17 个编译错误）再实现；最终 195 passed / 0 failed / 1 ignored（新增 10 个单测，覆盖：查询规划响应解析的行/JSON 数组/编号/引号/空行/去重/80 字截断/非法回退、URL 规范化与合并去重打分、低相关或空结果触发一次重试且最多一次、`Source` 严格 JSON 校验与旧会话兼容 / user 禁 `sources` / 非法 URL 与超长 / 多余键拒绝、`SearchStatus` 新事件编解码及各阶段非法值拒绝、注入提示词保留 `[n]`/不可信声明/资料不足且不再要求末尾来源清单）。
- **门禁**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`pnpm --dir frontend build`、完整 `scripts/check.ps1 -SkipInstall` 退出 0 且输出 `CHECK OK`（195 passed / 1 ignored，release 成功）。
- **VM 交互（Windows 11 VM，release `floatlite-011.exe`，隔离数据目录，mock AI/规划服务 + mock Bing RSS/HTML via hosts + 本地自签证书）**：
  - 成功：点联网发送中文问题 → 顶部先「正在搜索…」（01），随后「已完成搜索，找到 3 篇资料」（02），正文 3 个行内标题 chip，末尾无统一来源清单；日志 `search: plan ok retry=false queries=2`、两次 `bing-rss hits=2`。
  - 行内来源：悬停 chip 显示原生 tooltip，含标题「Rust 内存占用优化」、摘要与 URL（04）；点击 chip 由系统浏览器打开 example.com（05，日志 `OpenUrl` + `open url host=example.com ok=true`）；Shift+点击复制 URL 到剪贴板、不触发 `OpenUrl`（06，guest 端 Shift+mouse 脚本）。
  - 历史重开：从历史页打开该会话，仍显示「已完成搜索，找到 3 篇资料」与行内 chip（08）；会话 JSON 的 assistant 带严格 `sources:[{title,url,snippet}]×3`，无检索词；日志 search 行只含规划成功/失败、查询个数、provider、条数、耗时、状态，无问题/检索词/标题/摘要/URL。
  - 低相关重试：mock 首轮返回低相关/解析失败 → 第二次规划 `retry=true` 换词后命中，最终「已完成搜索，找到 2 篇资料」（10）；重试最多一次由单测与 mock 调用次数共同验证（mock 只收到两轮规划）。
  - 失败：mock 返回 503 约 28 s 后顶部「检索失败，已按已有知识回答」，回答仍生成「本次未检索到可用资料，我按已有知识回答：…」（11）；日志 WARN 检索失败，无查询/URL。
  - 关闭联网 / 新会话：另一会话关闭联网后发送，无检索状态行，mock 收到 plain 请求（12）。
  - 退出：面板关闭后 180 s 默认空闲销毁，日志 `destroying child pid=11216 (idle timeout)` / `panel: exiting`，`mem.ps1` `webview2=0`；再从悬浮球右键菜单「退出 FloatLite」正常退出，日志 `shell: shutdown complete` / `shell: exiting`，无 `floatlite-011` 残留（仅系统 SearchHost 的 WebView2）。
- **内存（scripts/mem.ps1，同 VM）**：面板打开（历史含图 + 待发附件 + 联网成功会话）8 进程 / 6 WebView2，WorkingSet 372.12 MB / Private 108.74 MB（壳 20.25+38.07，其余为 WebView2 子进程）；关闭面板并等默认 180 s 空闲销毁后 1 进程，WorkingSet 18.99 MB / Private 3.59 MB，`webview2=0`。对比同 guest 009 面板打开 164.43 / 113.63 MB、关闭后 1.86 / 4.41 MB：Private 变化 +约 5 MB 以内（WS 随 WebView2 进程调度波动，不可直接下结论），未新增线程/进程；008 host 496.07 / 244.16 不可与 guest 直接比。
- **隐私 / 恢复**：会话 JSON 仅 assistant `sources`（标题/URL/摘要），无检索词、无规划输入；日志无问题/检索词/标题/摘要/URL；mock 验收后已恢复 guest 原 WinHTTP/WinINet 代理、hosts 备份、删除测试证书、停止 mock 并清理隔离数据目录。
- **偏差 / 遗留**：真实 Bing 命中质量未在 VM 验证（网络经代理限制，验收用 mock 替代，属于未覆盖项）；用户提到的「A」原文在会话中缺失，暂按 assistant 可选 `sources` 实现（D033），收尾需用户确认；规划提示词要求每行 ≤40 字、解析器截断上限 80 字（SPEC 已注明）；失败/无来源历史重开不显示状态行（按不做项）。
