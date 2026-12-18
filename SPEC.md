# SPEC · 004 AI 对话（已完成 · 2026-12-18）

> 状态：2026-12-18 完成实现与 release 真机 / 本地 mock 端到端验收，分支 `slice-004`。Q3 选项 1（D017）、Q8 排期已确认；前置 ISSUE-0005/0006/0007 已修复并实测（`fixed`，D018）。**Q3 第 3 问（配置屏字段：是否增加「官网链接」、是否保留「模型」）在实现期间未获用户答复**，按推荐默认实现：只借鉴 API Key 控件（掩码 / 显隐 / 复制 / 清除），保留「模型」，不增加「官网链接」；用户 2026-12-18 已确认接受该默认字段（D022）。用户 2026-12-18 手测真实第三方 OpenAI 兼容服务正常。
> 视觉基线：002（瓷白松石）；相关决策：D008 / D012 / D016 / D017 / D018 / D019（D016 复评）/ D022 / D023（004 收尾）。

## 一句话目标
让 FloatLite 真正能对话：接口配置、Windows 凭据、会话历史、HTTP 流式请求与 SSE 解析全部由 Rust 壳侧负责，WebView2 面板只按事件渲染；交付 002 已定的对话、历史、AI 配置三屏与标注「004 实现」的核心状态。

## 为什么现在做
- 001/002/003 已把常驻壳稳定在约 11 MB WS / 1.7 MB Private（空闲），并锁定视觉基线与 `--panel` 子进程边界；004 是下一条「真正可用」的能力。
- 002 已把 AI 配置（D012）、对话、历史、反馈与错误、内容排版画成稿并标注「004 实现」；本片 UI 按稿落地。
- 004 也是 D016 的复评触发点；复评已写入 D019：继续保留 WebView2 面板子进程（空闲销毁），暂不切纯 Rust 原生 UI。

## 方案取向（A1 / B1 / C1 采用；D 按 Q3 选项 1）

### A. 流式 HTTP 传输
| 方案 | 取舍 | 结论 |
|---|---|---|
| **A1 WinHTTP（推荐）** | 系统 TLS / 代理 / HTTP2 协商，不引入异步运行时，壳内存与二进制增量小；需写 Win32 绑定、取消与读取循环 | 采用（004，`src/ai/http.rs`） |
| A2 reqwest(blocking) + rustls | 生态成熟、代码少；引入 tokio/hyper/rustls，二进制与内存上升，还要处理根证书 | 备选 |
| A3 独立 AI worker 子进程 | 隔离/崩溃恢复最好；凭据与历史要跨进程，生命周期和 IPC 复杂，005 的 worker 才规划本地推理 | 004 不采用 |

### B. 历史存储
| 方案 | 取舍 | 结论 |
|---|---|---|
| **B1 每会话一个 JSON 文件（推荐）** | 无新依赖，删除/损坏隔离好；列表与搜索读取目录，普通用量足够；后续可换 SQLite | 采用（Q4） |
| B2 SQLite（rusqlite bundled） | 查询与索引强、单文件；新增 C 编译依赖，二进制变大 | 备选 |
| B3 单个大 JSON | 实现最简单；每次全量重写，一个损坏影响全部历史 | 不采用 |

### C. Markdown 渲染
| 方案 | 取舍 | 结论 |
|---|---|---|
| **C1 markdown-it（`html: false`）+ 围栏代码纯文本（推荐）** | 成熟、安全边界清晰，覆盖标题/表格/引用/列表/链接/代码块；bundle 增加少量体积 | 采用（Q6 核心，不含高亮） |
| C2 自写轻量解析器 | 无新依赖、包小；表格/引用/链接等边界容易出错，XSS 风险高 | 不采用 |
| C3 完整 Markdown + 语法高亮（highlight.js） | 视觉更丰富；bundle 与 WebView2 内存上升 | 留 004b |

### D. 密钥与配置屏（Q3 选项 1 已确认；字段按默认实现）
用户选择 Q3 选项 1（D017）：密钥仍只存 Windows 凭据管理器（target `FloatLite/AI-API-Key`），只在 Rust 读写并用于向用户配置的接口地址发请求，永远不进仓库 / 日志 / 历史 / 配置文件；例外是 AI 配置页可按用户操作经 Rust 取回密钥，用于密码框掩码显示、眼睛显隐、复制与清除。配置屏字段按默认实现：接口类型（仅「OpenAI 兼容（流式）」，禁用显示）、接口地址、模型、Windows 凭据管理器卡片（设置密钥…）、测试连接与保存；不包含「官网链接」。Q3 第 3 问 2026-12-18 已确认按该默认字段（D022）；模型输入框右侧增加「获取模型列表」按钮与单选搜索弹层（D023）。

## 做什么（已完成）
1. **AI 引擎（Rust 壳内）**
   - 配置：接口类型（仅「OpenAI 兼容（流式）」）、接口地址、模型名；存 `%LOCALAPPDATA%\FloatLite\config.json`（无密钥）。保存前校验：只接受 http/https、拒绝 URL 内嵌用户名/密码、限制长度、去掉末尾斜杠；接口地址按 base URL 处理（`{base}/chat/completions`，若已填完整 `/chat/completions` 端点则直接使用并从同一地址推导 `/models`）。
   - 密钥（Q3 选项 1，D017）：只存 Windows 凭据管理器（`CredWriteW` / `CredReadW` / `CredDeleteW`，generic credential），只有 Rust 读写；网络请求只由 Rust 发往用户配置的接口地址。AI 配置页通过受白名单限制的 IPC 向 Rust 请求密钥，用于密码框掩码显示、眼睛显隐、复制与清除；前端不写入 `localStorage` / 配置 / 历史 / 日志，不回显到错误信息，测试连接与对话请求仍走 Rust。
   - 请求：`POST {base}/chat/completions`，`stream: true`，消息为当前会话上下文；SSE 增量解析：跨 chunk 的 UTF-8 多字节、半行缓冲、`data:` 多行拼接、注释行、`[DONE]`、`finish_reason`、`error` 负载、非 2xx 的 JSON 错误。支持停止 / 取消；同一时刻只允许一个活动请求。
   - 传输：A1 WinHTTP（`Win32_Networking_WinHttp`）；请求在独立线程执行，事件经现有事件队列回主线程，不阻塞窗口消息循环。
   - 状态机：未配置 / idle / streaming / stopping / done / error / interrupted；错误映射为一行原因 + 一个动作（未配置、401/403 密钥无效、429 限流 + 倒计时、网络 / 超时 / 连接中断、其它），不显示堆栈 / 请求 ID / 原始 JSON；错误保留已有消息与已生成内容并可重试 / 重新生成，发送前校验失败保留草稿。
   - 测试连接：使用当前表单值 + 已存凭据，不保存配置；`GET {base}/models` 校验密钥并检查模型存在，返回模型、耗时、TLS 证书有效；失败保留输入并给具体原因。Q2 已确认：`/models` 404/405 时回退到最小 `chat/completions`（max_tokens=1）；HTTP 明文地址显示「未使用 HTTPS」。
2. **会话与历史（Rust 壳内）**
   - 首次发送即创建会话；消息分 user / assistant，assistant 带状态（streaming / done / error / interrupted）与时间；标题取首条用户消息压缩后的前 20 字（Q6 已确认：重命名留 004b / issues，本片未做）。
   - 持久化：B1，`%LOCALAPPDATA%\FloatLite\history\` 下每个会话一个 JSON 文件，原子写（临时文件 + 替换）；只存会话标题 / 时间 / 消息与状态，不存密钥、请求头或原始 HTTP 响应；损坏文件跳过并记日志。
   - 列表（按最近时间）、打开、本地搜索（标题 + 正文，Rust 过滤，不调用模型 / 不联网）、单条删除、清空全部（二次确认）；删除只影响历史，不动配置与凭据；重命名 / 导出等留 004b / issues（Q6）。
   - 壳保存生成中的当前会话状态；面板隐藏、空闲销毁或重建子进程后，生成中重开可恢复流式（S1 恢复状态）；Q5 已确认：隐藏 / 关闭面板后生成继续在壳内到结束并落库，面板内可「停止」；空闲销毁只销毁面板子进程，不终止生成线程。实现说明：若生成已在面板缺席期间完成且随后空闲销毁，重开恢复最近完成会话；点击「新建」后重开保持空态（2026-12-18 已实现并实测，D023）。
3. **协议与前端**
   - 扩展 `src/core/protocol.rs` 与 `src/core/ipc.rs` 的行 JSON 协议（严格字段校验、长度上限、单测）：
     - 前端→子进程：沿用 `close` / `ping` / `drag` 以及 D018 的 `ready` / `resize`，新增对话（发送 / 停止 / 重试 / 重新生成）、历史（列表 / 搜索 / 打开 / 删除 / 清空）、配置（读取 / 保存 / 测试连接）、密钥读取 / 写入 / 清除（仅经 Rust，白名单命令，D017）。普通复制与渲染类交互不经过壳；密钥复制经壳取回后由配置页写入剪贴板。
     - 子进程→壳：`command`（携带上述扩展命令）与现有生命周期事件。
     - 壳→子进程：现有 `prepare` / `show` / `hide` / `quit`，新增状态快照与事件（`chat_delta` / `chat_done` / `chat_error` / `history_*` / `config_*` / 凭据状态变化）。
     - 前端（Vue 3）：对话屏（空态、恢复、流式、错误行内重试、停止、复制 Toast、重新生成、长对话回到底部）、历史屏（搜索 / 空态 / 确认）、AI 配置屏（接口类型 / 地址 / 模型；API Key 控件按 Q3 选项 1，含掩码 / 眼睛显隐 / 复制 / 清除；无官网链接；测试连接三态、保存、尚未测试）；标题栏 / 状态栏文案按稿。
     - 密钥：按 Q3 选项 1（D017），面板内密码输入框（默认圆点、可眼睛显隐、可复制），不再弹 Rust 原生模态；清除密钥入口保留并二次确认。密钥不进日志 / 历史 / 配置 / 仓库，测试失败不回显密钥。
   - Markdown：C1（markdown-it，`html: false`）；安全渲染标题 / 段落 / 粗斜体 / 行内代码 / 围栏代码块（语言标签 + 复制）/ 引用 / 列表 / 表格 / 链接 / 分隔线；不执行原始 HTML 与脚本、不加载远程资源，拒绝 `javascript:` 等链接；远程图片显示占位文本。Q6 已确认：语法高亮留 004b / issues，本片不做。
   - 加号菜单「上传文件或图片 / 截图提问」为 005 预留：004 中禁用或提示「将在 005 提供」，不弹文件选择、不发请求。
4. **测试与证据**
   - 单测 71 项（SSE 解析、配置 URL 校验、历史存取与搜索、协议往返、错误映射、凭据校验、HTTP 状态 / 失败映射、Debug 脱敏、上下文拼装等）；不把真实密钥写进测试。
   - 本地 mock SSE 服务跑通端到端流式（release，144 DPI）；真实第三方 OpenAI 兼容服务由用户 2026-12-18 手测正常（自动化端到端仍为本地 mock）。
   - 完整 `scripts/check.ps1` → `CHECK OK`；`mem.ps1` 对比 003 基线；空闲销毁后无面板 / msedgewebview2 残留；密钥默认掩码，仅在配置页显隐时可出现在 WebView 内存 / DevTools；仓库、构建产物、日志、历史与配置无密钥。

## 不做什么
- 005：截图 / OCR / ASR / 本地 LLM worker、附件上传与图片理解；加号菜单两项只是占位。006：全系统划词。
- 设置扩展：外观 / 主题 / 热键录制 / 语言 / 导出历史 / 更新 / 退出确认 / 完整设置首页（本片只做 AI 配置）；首次引导。
- 不重画悬浮球、不嵌入 RT_ICON、不创建快捷方式、不做多显示器支持（已记入 `docs/issues/`）。
- 不做多服务商适配（Q1 已确认 004 只做 OpenAI 兼容；Anthropic / Responses API 等以后再说）、账户登录、用量计费、云同步、跨设备。
- 不做自动摘要 / 自动裁剪上下文 / token 计费显示（Q7 已确认默认发当前会话全部消息，超长由服务端报错并提示）；不做语法高亮（Q6 已确认留 004b / issues）。
- 不把面板改成纯 Rust UI；不改现有热键 / 拖拽 / 关闭行为；不引入 CDN / 远程字体 / 远程资源。004 前置已完成 ISSUE-0005/0006/0007（D018）；本片不继续扩面板壳 / 多显示器。
- 不并发多个生成：同一时刻只允许一个活动请求（新发送在生成中禁用；停止后再发）。
- 不做会话重命名 / 消息编辑 / 导出 / 语法高亮（Q6 确认留 004b / issues）。

## 已确认（2026-12-17/18 用户答复）
- **Q1 接口范围**：004 只做 OpenAI 兼容（`POST {base}/chat/completions` + SSE）；接口类型暂只有这一项，Anthropic / Responses API 等以后再说。
- **Q2 测试连接**：同意默认方案（`GET {base}/models` 为主；404/405 回退最小 chat 请求；HTTP 显示「未使用 HTTPS」）。
- **Q3 密钥规则（2026-12-18，选项 1）**：密钥仍只存 Windows 凭据管理器、只在 Rust 读写 / 发请求，不进仓库 / 日志 / 历史 / 配置；AI 配置页可按用户操作经 Rust 取回密钥用于掩码显示、显隐与复制（D017）。Q3 第 3 问（配置屏字段）未获答复，按默认实现。
- **Q4 历史存储**：采用 B1，每会话一个 JSON 文件，落 `%LOCALAPPDATA%\FloatLite\`，跨重启保留；删除 / 清空只删历史，不动配置与凭据。
- **Q5 生成中关闭面板**：继续在壳内生成到结束并落库；面板内可「停止」；空闲销毁只销毁面板子进程。
- **Q6 UI 范围**：先做核心闭环（AI 配置、流式对话、停止 / 错误重试 / 重新生成 / 复制 / Markdown 基础、历史列表 / 搜索 / 删除 / 清空、新建 / 恢复、回到底部）；消息编辑 / 删除、导出、会话重命名、语法高亮、「N 条新回复」留 004b / issues。
- **Q7 上下文**：每轮发送当前会话全部历史消息，不自动截断 / 摘要；超长由服务端报错并提示。
- **Q8 排期（2026-12-18）**：先修 ISSUE-0005（面板卡加载），再把 ISSUE-0006（位置记忆）/ 0007（可缩放）作为 004 前面板壳改造；缩放默认最小 360×480 逻辑像素、最大不超工作区，关闭/重启记住位置与尺寸（D018）。三项已完成并验证（见下节）。
- **技术方案**：A1 WinHTTP、B1 每会话 JSON、C1 markdown-it 按草稿推荐采用（已定）。

## 004 前置结果（2026-12-18，ISSUE-0005/0006/0007，状态 fixed）
- **0005 面板卡加载**：根因是页面加载 / 重新加载晚于 `show` 时，一次性 `evaluate_script("window.__floatliteShown()")` 丢失；修复为前端挂载后发 IPC `ready`，壳在可见时通知，`on_page_finished` 在可见时补发，`__floatliteShown` 幂等。debug + `--dev-url` 与 release 各验证；release 连续 10 次冷打开（含空闲销毁重建）10/10 进入「就绪」空态（`docs/shots/004-pre-0005-release-10-cycles.png`）。
- **0006 位置记忆 / 0007 可缩放**：窗口 `WS_THICKFRAME` + `WM_NCCALCSIZE` 0；8 个边缘 / 角把手；最小 360×480 逻辑像素、最大当前工作区；`panel.json` 原子保存位置与逻辑尺寸，启动加载、打开时按工作区夹紧；首帧快窗与失败态跟随同一 rect。release + 144 DPI 实测 8 个把手、最小 / 最大、移动后关闭重开，以及杀进程重启后恢复（`docs/shots/004-pre-0006-release-restart-geometry.png`、`004-pre-0007-panel-min-360x480.png`、`004-pre-0007-panel-max-2560x1528.png`）；QW-3 失败态在 360×480 逻辑几何下实测 540×720（`004-pre-0007-quick-error-360x480.png`）。100% DPI 实机未测，96 DPI 数学由单测覆盖。
- **门禁**：完整 `scripts/check.ps1` → 38 tests passed，`CHECK OK`（当时）。

## 实现中未获确认的字段（2026-12-18 已确认，D022）
- **Q3 第 3 问 · 配置屏字段**：用户 2026-12-18 确认接受默认字段：接口类型（仅 OpenAI 兼容，禁用显示）、接口地址、模型、Windows 凭据管理器卡片（密钥设置），不包含「官网链接」；API Key 控件含掩码 / 显隐 / 复制 / 清除。
- 无其它阻塞项：Q3 选项 1、Q8 排期与 A1/B1/C1 已确认。

## 验收与证据
2026-12-18，release 构建（`target/release/floatlite.exe`）+ 本地 mock（端口 8765，SSE）、慢 mock（8766），2560×1600@144DPI；面板约 630×900 物理像素。以下截图均在 `docs/shots/`。

| # | 验收项 | 预期 | 结果 | 证据 |
|---|--------|------|------|------|
| 1 | 流式对话 | 配置后可发送；增量显示；生成中可停止并保留已生成内容；错误可重试且不清空输入 | 通过（本地 mock 自动化；用户 2026-12-18 真实第三方服务手测正常） | 首轮流式增量与停止：`004-stop-streaming.png` / `004-stop-after.png`（interrupted，保留 1496 chars）；隐藏继续生成 60 段：`004-hidden-during-stream.png`（mock 在隐藏期间 `LONG STREAM DONE`）；HTTP 500 错误与重试：`004-chat-error-retry.png`（用户消息保留、错误条 + 重试 + 重新生成）、`004-chat-error-retry-attempt.png`（点重试后日志 `Ai(Regenerate { session_id: "1a287a6c74b443c3" })`，mock 第二次 POST，日志 22→23）；发送前校验失败保留草稿（`frontend/src/store/ai.ts:284-295`）。 |
| 2 | 密钥安全（Q3 选项 1，D017） | 只存 Windows 凭据管理器；仅 AI 配置页经 Rust 取回用于掩码显示 / 显隐 / 复制；不进仓库 / 日志 / 历史 / 配置，测试与请求仅由 Rust 发往配置的接口；测试失败不回显密钥 | 通过 | 密码框默认圆点；眼睛显示、复制值（过程验证，含明文临时截图已删除）；清除二次确认后 `cmdkey /list` 无 FloatLite，重录后为 `LegacyGeneric:target=FloatLite/AI-API-Key`；`config.json` = `{"base_url":"http://127.0.0.1:8765/v1","model":"mock-model","version":1}` 无 key；重建后日志仅 `ipc: Ai(ConfigSave ... key: Some("[redacted]"))` / `Ai(Send { session_id: None, text_chars: 12 })`；收尾扫描 `%LOCALAPPDATA%\FloatLite` 与仓库非 node_modules/target/.git 文件无测试密钥明文；单测 `request_debug_redacts_secrets_and_prompt`。 |
| 3 | 测试连接三态 | 进行中 / 成功（模型 · 延迟 · 证书）/ 失败（一句原因 + 重试）且不保存配置 | 通过 | 进行中 `004-config-test-running.png`（8 s 慢 mock，文案「测试中…」）；成功 `004-config-test-success.png`（193 ms）与 `004-config-test-slow-success.png`（2558 ms）；失败 `004-config-test-failure.png`（无监听端口，一句原因 + 动作，无密钥）；测试期间磁盘 `config.json` 保持 8765，`runTest` 不保存配置。 |
| 4 | 历史 | 跨重启保留；本地搜索不联网；删除 / 清空需确认；只删历史 | 通过 | 重启后历史列表与打开恢复：`004-history-list.png`、`004-history-reopen-after-restart.png`、`004-history-reopen-top.png`（6 条消息含 Markdown 与错误/停止状态）；本地搜索 `004-history-search.png`，搜索前后 mock 日志行数均 21，应用日志 `HistoryList { has_query: true }`；单条删除确认 `004-history-delete-confirm.png`（删后仅余另一 JSON，config / 凭据不变）；清空确认 `004-history-clear-confirm.png`、`004-history-cleared.png`（historyCount=0，config 仍 8765，凭据仍 1 条，日志 `HistoryClear`）。 |
| 5 | 面板重建恢复 | 生成中 / 隐藏 / 空闲销毁后重开显示正确状态；无残留子进程 | 通过（2026-12-18 收尾补测） | 004 原轮次：发送后隐藏，日志 `panel: destroying child pid=2744 (idle timeout)` 时 mock 未完成，history 仍 streaming；之后 mock `LONG STREAM DONE`，history 转 done（2040 chars）。生成中销毁 panel（pid=21580）后重开恢复流式（`004-idle-reopen-while-streaming.png` → `004-idle-reopen-streaming-done.png`）。2026-12-18 补测：长流隐藏 → 空闲销毁（`destroying child pid=12752 (idle timeout)`）→ 完成后重开恢复最近完成会话（`0009-reopen-done.png`）；点「新建」后销毁重开仍为空态（`0009-newchat-reopen.png`）；生成中销毁重开恢复流式并完成（`0009-reopen-streaming.png`、`0009-streaming-done.png`）。 |
| 6 | Markdown 安全 | 原始 HTML / 脚本不执行；危险链接被拒；代码块可复制；不加载远程资源 | 通过（代码审阅 + 注入样例） | `frontend/src/lib/markdown.ts:6-11` `html:false`、`:13-25` 仅 https? 转 `span.md-link`（点击复制）、`:29-35` 图片只出占位文本、`:38-52` 围栏代码转义并带复制按钮；真机样例：`<script>` 显示为纯文本、`javascript:` 链接不成为锚点、远程图显示 `[图片：远程图]`、代码块复制后剪贴板为代码文本（`004-codeblock-copy.png`）；未引入远程资源。前端无单测脚本。 |
| 7 | 门禁 | `scripts/check.ps1` 退出 0 且输出 `CHECK OK` | 通过 | 收尾完整运行：74 tests passed / 0 failed（004 原为 71），fmt / clippy 通过，前端 typecheck + build，release 构建成功，`CHECK OK`（2026-12-18）。 |
| 8 | 内存与视觉 | 常驻壳不回归（对比 003 基线）；按 002 稿目视核对 | 通过（附观察项） | 启动空闲壳 11.05 MB WS / 1.67 MB Private（003 空闲 10.89 / 1.64）；使用过面板后壳约 17.09 / 3.44（观察项）；打开面板（空态，`mem.ps1` 修正后全量 8 进程）402.83 / 173.69，使用历史后另测 391.99 / 152.69（003 记录 399.96 / 192.82）——仍以 WebView2 为主，D016 复评保留方案（D019，见 ISSUE-0001）；视觉按 002 瓷白松石、20px 圆角、teal 主色、配置 / 历史 / 消息操作目视核对（`004-*.png`）；约 20 张验收截图。 |

> ISSUE-0005/0006/0007 已在 004 前修复并实测；004 验收中回归了面板打开 / 关闭、缩放与几何持久化（面板几何测试沿用 004 前置证据，本片未再逐一重测 8 个把手）。

## 涉及文件（已完成）
- 新增：`src/ai/{mod,config,credentials,history,engine,http,sse,protocol}.rs`；`frontend/src/components/{ChatView,ConfigView,HistoryView,MarkdownBody,ChatErrorAlert,Icon}.vue`；`frontend/src/lib/{ai,markdown,format,clipboard}.ts`；`frontend/src/store/ai.ts`。
- 更新：`src/core/{protocol,ipc}.rs`、`src/panel_host.rs`、`src/panel_child.rs`、`src/app.rs`、`src/events.rs`、`src/lib.rs`、`Cargo.toml`（WinHTTP / Credentials features）、`frontend/package.json` / `frontend/pnpm-lock.yaml`（markdown-it）、`frontend/src/App.vue`、`frontend/src/env.d.ts`、根文档与 `docs/`。
- 工具：`scripts/mem.ps1` 修正为汇总所有 `floatlite` 进程（壳 + `--panel` 子进程）及其 WebView2 后代，避免只取第一个 floatlite 时漏算壳。
- 不改：`docs/issues/` 中 003 遗留项的实现（除 004 复评记录外）；不碰 006。
- 已完成（004 前置，D018）：`src/app.rs`、`src/core/layout.rs`、`src/core/protocol.rs`、`src/core/ipc.rs`、`src/panel_child.rs`、`src/panel_state.rs`、`src/lib.rs`、`frontend/src/App.vue`。

## 风险 / 遗留
1. **真实第三方服务（用户已手测）**：自动化端到端使用本地 mock SSE（请求 / 流式 / 超时 / HTTP 500 / 429 触发器）；用户 2026-12-18 录入真实密钥手测真实 OpenAI 兼容服务，结果正常。后续接入其它兼容服务仍需按需验证。
2. **内存 / D016 复评（D019）**：打开面板仍以 WebView2 为主（约 392–403 MB WS / 153–174 MB Private）；004 需要富文本 / Markdown 渲染，保留 `--panel` 子进程 + 空闲销毁方案，未达 ≤80 MB 初始预算；继续由 ISSUE-0001 跟踪。
3. **Q3 第 3 问字段**：2026-12-18 用户确认接受默认字段（无官网链接、保留模型，D022）。
4. **完成后重开**：2026-12-18 起恢复最近完成会话；点击「新建」后重开保持空态（D023）。
5. **壳使用后内存观察**：启动空闲 11.05 / 1.67 MB，使用过面板后约 17.09 / 3.44 MB；绝对量仍小，后续可观察是否需要 `EmptyWorkingSet` 或避免常驻大缓冲。
6. **上下文与费用**：不自动截断可能触发上下文超限；长对话每次请求携带全部历史，费用与延迟随轮数增长，留待后续优化。
7. **本地历史隐私**：历史按明文 JSON 存本机用户目录；需要更严保护（加密 / 掩码 / 自动清理）时另立决策。
8. **兼容性**：OpenAI 兼容服务千差万别（base URL 是否含 `/v1`、`/models` 是否存在、错误 JSON 形态、429 `Retry-After`、SSE chunk 边界）；解析与错误映射已按保守方式实现并单测，目前至少 1 个真实第三方服务由用户 2026-12-18 手测正常，覆盖仍有限。
9. **遗留**：ISSUE-0001（打开面板 WebView2 内存，open）、ISSUE-0011（符号计算 worker，deferred）；0002 已接受挂起现状（D022），0003/0004 已修复，100% DPI 实机缩放（0007）仍未测。
