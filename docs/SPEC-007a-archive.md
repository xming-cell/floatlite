# SPEC · 007a 上下文轻量显示

> 状态：已完成（2026-12-22，分支 `slice-007`，tag `slice-007a`）。由原 007 拆分（见 `SLICES.md` 与 `docs/decision-log.md` D020 第 4 条）。
> 固定读取顺序：`docs/FILEMAP.md` → `SLICES.md` → `SPEC.md`（本文件）→ 按需查 `LOG.md` / `TROUBLESHOOTING.md` / `docs/decision-log.md`。

## 一句话目标
在 AI 配置页提供可选的「上下文上限（tokens）」，优先用服务端 `usage.prompt_tokens`（不支持自动回退到本地粗估 `≈`），并在对话页状态栏提供轻量的上下文占用指示、明细浮层与超长「新建会话」引导。

## 为什么现在做
- D020 决定不自动截断/摘要（发送全部历史），长对话需要让用户看到上下文占用并在接近/超出上限时主动新建会话。
- 原 007 包含「联网搜索」与「上下文轻量显示」，拆分为 `007a`（纯本地、零外部依赖）与 `007b`（需实测免费搜索源与引用），风险更低、验收更清晰。

## 做什么

### 1. 可选配置字段 `context_limit`
- `src/ai/config.rs`：`AiConfig` 新增 `context_limit: Option<u32>`（默认 `None` = 未知；合法范围 `1024..=2_000_000`）。
- `config.json` 仍保持 `version: 1`：读取时缺字段或 `null` 按 `None` 兼容旧配置，未知字段仍拒绝；写入时 `None` 省略字段、`Some(n)` 写入 `"context_limit": n`。
- `ConfigView.vue` 在「服务」卡片「模型」下方增加可选输入「上下文上限（tokens）」，附快捷填入芯片（`8K` / `32K` / `64K` / `128K` / `清除`）；留空保存即为未知。

### 2. 服务端 `usage.prompt_tokens` 与兼容回退
- `src/ai/engine.rs`：流式聊天请求默认尝试携带 `"stream_options": { "include_usage": true }`。
- 若服务端返回 HTTP 400 且错误文本指示不支持 `stream_options` / `include_usage` / unknown field 等，则在进程内缓存不支持标记（`AtomicBool`）并自动去掉该字段重试一次，后续请求不再携带。
- 解析 SSE 事件顶层 `usage.prompt_tokens`（含 `choices: []` 的末尾 usage chunk）。
- `AiService` 在内存按 `session_id` 保存最近一次服务端实测 `ContextUsage { prompt_tokens, request_message_count }`（随 `delete` / `clear` 清理；不改历史文件 schema）。
- 新增协议事件 `AiEvent::ContextUsage { session_id, prompt_tokens, request_message_count }`；`AiEvent::Sync` 增加 `context_limit: Option<u32>` 与当前会话的 `context_usage: Option<ContextUsage>`；`AiRequest::ConfigSave` 增加可选 `context_limit: Option<u32>`（`None` 或 `null` 为未知）。

### 3. 上下文估算与超长错误识别（纯逻辑）
- 新增 `src/ai/context.rs`：
  - `estimate_text_tokens(text: &str) -> u32`：透明粗估——CJK / 非 ASCII 字符约 1 token，ASCII 每 4 字符约 1 token（向上取整）。
  - `is_context_length_error(message: &str) -> bool`：识别常见 OpenAI 兼容上下文超长提示（`context_length_exceeded`、`maximum context length`、`too many tokens`、`prompt is too long`、`token limit`、`上下文超长` / `超过上下文` 等）。
  - 在 HTTP 400/413 与 SSE `stream_error` 中若命中超长错误，统一映射为 `UiError { message: "上下文已满，请新建会话继续", action: Some("新会话"), retry_after_seconds: None }`，复用既有错误条「新会话」按钮动作。

### 4. 状态栏指示与明细浮层（前端）
- 新增 `frontend/src/lib/context.ts`：与 Rust 一致的透明估算函数及格式化工具（如 `1.2K` / `≈12%`）。
- 对话页（`view === 'chat'` 且当前会话有消息时）在状态栏显示可点击的小指示：
  - 已配置 `context_limit`：显示 `上下文 12%`（精准）或 `上下文 ≈12%`（估算）；`≥70%` 变为 `--warn`，`≥90%` 变为 `--danger`。
  - 未配置 `context_limit`：只显示 `≈ 1.2K tokens`（或 `N tokens`），**不带百分比**。
- 点击打开瓷白松石小浮层（点外部 / `Esc` / 切视图自动关闭）：
  - 汇总行 + 有上限时的细进度条（normal / warn / danger）。
  - 分项明细：`系统提示`（0，预留）、`工具定义`（0，预留）、`对话消息`、`本次检索资料`（0，预留给 007b）。
  - 若有服务端实测值，单列「服务端实测（上次请求）：N tokens」；若输入区有草稿，单列「输入草稿：≈ D tokens」。
  - `≥70%` 时显示提示与「新建会话」按钮（生成中禁用）；底部提供「设置上下文上限」链接跳到 AI 配置页。

## 不做什么
- 不做 007b 联网搜索 / provider / 引用链接跳转。
- 不做自动截断、自动摘要、滑窗丢消息（维持全部历史语义）。
- 不做金额 / 计费 / 价格表显示。
- 不改历史 JSON 文件 schema（`usage` 仅内存保留，重开历史走本地估算）。
- 不引入新依赖。

## 验收与证据方式
| # | 验收项 | 预期 | 证据 |
|---|---|---|---|
| 1 | 配置持久化与兼容 | 可填 `8K`/`32K`/`64K`/`128K`、手填、留空清除并重启保持；旧 `config.json` 缺字段兼容；非法值拒绝 | 单测 + 交互截图 |
| 2 | `usage.prompt_tokens` 与回退 | 支持 `include_usage` 时收到真实 `prompt_tokens` 不带 `≈`；服务返回 400 拒 `stream_options` 时自动去掉字段重试并缓存 | 单测 + mock 服务实测日志 |
| 3 | 状态栏与明细浮层 | 有消息时显示；无上限不带百分比；有上限显示百分比且 ≥70% 变色；点开看 4 项明细 + 实测/草稿；点外部/Esc 关闭 | release 截图（常规 / 无上限 / ≥70% / 浮层展开） |
| 4 | 70% 提示与超长错误 | ≥70% 浮层提示并可点「新建会话」；服务端报上下文超长时明确「上下文已满，请新建会话继续」且「新会话」按钮可用 | 单测 + mock 超长错误实测截图 |
| 5 | 隐私与门禁 | 日志无消息正文；完整 `scripts/check.ps1` 退出 0 + `CHECK OK` | check.ps1 输出 + 日志检查 |

## 涉及文件（同步 `docs/FILEMAP.md`）
- 新增：`src/ai/context.rs`、`frontend/src/lib/context.ts`、`docs/shots/007a-*.png`。
- 修改：`src/ai/mod.rs`、`src/ai/config.rs`、`src/ai/protocol.rs`、`src/ai/engine.rs`、`frontend/src/lib/ai.ts`、`frontend/src/store/ai.ts`、`frontend/src/components/ConfigView.vue`、`frontend/src/App.vue`、`docs/FILEMAP.md`、`SLICES.md`、`SPEC.md`、`LOG.md`。
- 不改：`src/capture.rs`、`src/selection/`、`src/tts/`、`src/ui/`、`HistoryView.vue`。

## 风险
1. 不同 OpenAI 兼容服务对 `stream_options.include_usage` 的报错文案不一，尽量覆盖常见关键字，并在进程内缓存避免每轮多一次失败往返。
2. 服务端返回 `prompt_tokens` 对应的是「上一轮请求体」的精确值；若本轮回复较长或用户继续追问，新消息增量用本地粗估补齐并标 `≈`，避免误导。
3. 历史会话重开后无内存 `usage`，按本地粗估 `≈` 展示。

## 验收记录（2026-12-22，release）

- 环境：Windows 11 VM 2258×1360@96 DPI；guest 隔离数据目录 `C:\FLTest\007a\data`；release 从本轮 `check.ps1` 构建产物上传；guest 本地 mock 服务 `127.0.0.1:18771`（未连真实供应商）。
- 第 1 条 配置持久化与兼容：单测覆盖 `context_limit` 范围（`1024..=2_000_000`）、`None` 省略、旧配置兼容、非法值拒绝；VM 交互实测配置页初始 `8192` → 点 `32K` 芯片得到 `32768` → 保存写 `config.json` → 重启打开配置页仍为 `32768`（`docs/shots/007a-config.png`）；点「清除」保存后字段从 `config.json` 消失、重启后输入为空（`docs/shots/007a-config-clear.png`）；四个芯片与「清除」的展示见 `docs/shots/007a-config.png`。手填 / 非法值以单测为准。
- 第 2 条 `usage.prompt_tokens` 与回退：mock 统计（`/__stats`）显示首轮请求带 `stream_options.include_usage=true`；`/reject-usage/v1` 第一次请求带字段并收到 HTTP 400 后自动去掉字段重试成功，随后两次请求均不再带（`[true, false, false]`）；guest 日志记录 `ai: 服务端拒绝 stream_options.include_usage，自动去掉字段重试并缓存`。`/v1` 下服务端 `prompt_tokens=1234` 在浮层「服务端实测（上次请求）」显示精确值 `1,234`；状态栏与汇总的 `≈` 为本地估算增量（见下方已知偏差 2）。`/v1` 与 `/high` 请求默认均带 `include_usage`。
- 第 3 条 状态栏与明细浮层：`docs/shots/007a-normal.png`（15%，`上下文 ≈15%`）、`007a-warn.png`（76%，黄色）、`007a-danger.png`（93%，红色）、`007a-no-limit.png`（无上限，`≈ 1.3K tokens`，无百分比）、`007a-popover.png`（4 项明细 + 服务端实测 + 输入草稿 + 汇总/进度条）；Esc 与点外部关闭分别见 `007a-popover-esc.png`、`007a-popover-outside.png`；「设置上限」进入 AI 配置页见 `007a-config-link.png`。阈值用 mock 注入 `prompt_tokens=6200/7600`（8192 上限的 76%/93%）验证。
- 第 4 条 70% 提示与超长错误：`007a-warn.png` 浮层显示 70% 提示与「新建会话」，点击后回到空态（`007a-newchat.png`）；服务端返回 400 `maximum context length` 时显示「上下文已满，请新建会话继续」与「新会话」按钮（`007a-full.png`）。
- 第 5 条 隐私与门禁：完整 `scripts/check.ps1` 退出 0，`149 passed; 0 failed; 1 ignored`，release 构建通过，`CHECK OK`；全量 guest 日志 8524 字节检索消息正文关键词（你好 / 模拟高 / 第一次 / 第二次 / 触发上下文 / 草稿 / 上下文已满）0 命中；日志只记录面板事件与 include_usage 回退。
- 已知偏差（与 SPEC 字面）：1) 浮层底部链接实际文案为「设置上限」（非「设置上下文上限」）。2) 服务端实测行显示精确值；状态栏在收到回复后因追加的本地估算尾部（assistant 回复 / 新草稿）标记 `≈`，`tailTokens=0` 时无 `≈`。3) 无上限示例实际输出 `≈ 1.3K tokens`（`1,257` 经 `formatTokenCount`）。4) 本片未单独测内存、未改进程模型；mock 结果不代表所有真实供应商的 `stream_options` 兼容行为。
- 截图清单：`docs/shots/007a-normal.png`、`007a-popover.png`、`007a-popover-esc.png`、`007a-popover-outside.png`、`007a-config-link.png`、`007a-config.png`、`007a-config-clear.png`、`007a-warn.png`、`007a-newchat.png`、`007a-no-limit.png`、`007a-full.png`、`007a-danger.png`。
