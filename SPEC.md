# SPEC · 006a 全系统划词：选区捕获与一次性工具条（已完成 · 2026-12-18）

> 状态：已完成（tag `slice-006a`，2026-12-18；分支 `slice-006`，起点 `39e1fbd`，slice-005 收尾）。用户 2026-12-18 最终决策见 D026（m00039）。本会话只做 006a；006b（追问卡片 / 进面板 / 写历史）留待后续。
> 固定读取顺序：README → SLICES → SPEC（本文件）→ LOG → TROUBLESHOOTING → docs/decision-log.md。

## 一句话目标
在任意 Windows 应用选中文本后，开启「划词助手」即可在选区上方看到轻量原生工具条，对选区做一次性的 AI 搜索 / 翻译 / 总结 / 复制；选区文本只留在内存，单次动作不进入会话历史、不打开面板（「去配置」除外）。

## 为什么现在做
- 004 的 AI 引擎与 005 的屏幕感知已具备；006 的视觉规范 `frontend/design/screens/selection.html` 早已落稿。
- 全系统划词涉及全局钩子与隐私边界，先把「选区捕获 + 一次性动作」做小、做实、可验证；追问与历史留在 006b，避免一次扩大隐私面与上下文模型。

## 做什么
1. **托盘开关与持久化**
   - 托盘右键菜单新增可勾选项「划词助手」，默认关闭；状态写入 `%LOCALAPPDATA%\FloatLite\selection.json`（仅 `version` / `enabled`，无文本），启动时读取并恢复；不新增全局热键。
   - 关闭时卸载鼠标钩子、隐藏工具条/结果窗、取消进行中的一次性请求并释放选区文本。
2. **选区捕获（仅 UI Automation）**
   - 开启后在壳进程安装 `WH_MOUSE_LL` 低级鼠标钩子；钩子回调只记录鼠标消息/坐标并入队，不在钩子里做 UIA 或网络。左键松开后短延迟（约 120 ms）由短命工作线程用 UI Automation 读取选区（`TextPattern.GetSelection`，必要时沿控件父链重试）。
   - 不读取剪贴板作为兜底；不复制选区；点击工具条自身不触发新捕获。用代数/请求号丢弃过期捕获结果。
   - 记录开关、钩子安装失败、捕获成功/失败（仅长度或错误类别），绝不记录选区文本、提示词、AI 结果或密钥。
3. **工具条（原生无焦点窗口）**
   - 开启后任意应用选中文本并松开鼠标，工具条出现在选区上方 8 逻辑 px，按选区所在显示器工作区水平夹紧、越界回退；按钮顺序 `AI 搜索 / 翻译 / 总结 / 复制`（本片不显示「追问」）。28 逻辑 px 高、14 px 圆角、白色半透明底、轻阴影；无焦点（`WS_EX_NOACTIVATE` + `WM_MOUSEACTIVATE` 返回 `MA_NOACTIVATE`）、置顶、不进任务栏/Alt+Tab。
   - Esc 或点击工具条/结果窗以外的区域关闭工具条与结果窗，取消进行中的请求并丢弃文本；无选区/空选区不显示。
4. **一次性动作与结果**
   - `AI 搜索` / `翻译` / `总结`：使用当前 AI 配置与主模型（接口地址、模型、Windows 凭据管理器密钥）做一次性流式请求；不读取、不写入、不修改会话历史，不阻塞/污染现有聊天；固定提示词，只有选区文本与固定提示进入请求。
     - AI 搜索：不接搜索 API，直接让当前模型基于自身知识回答；明确这是 006a 行为，007 再增强联网搜索与引用。
     - 翻译：不新增翻译模型配置项，复用主模型；原文主要为中文时译为英文，否则译为简体中文，仅输出译文。
     - 总结：用简洁中文总结要点。
   - 结果以原生 tooltip 式结果窗在工具条下方（空间不足时上方/夹紧）流式显示；工具条位置不因加载/结果/错误跳动；结果窗支持滚轮滚动与关闭；不渲染 Markdown、不写历史、不落盘。
   - 状态：加载「AI 搜索中…」+「可继续操作，结果见下方」；失败显示「AI 搜索失败」+ 简短原因 + 「重试」（保留本次选区重试）；未配置显示「尚未配置 AI」+「填写接口地址、模型和密钥后可用」+「去配置」（打开面板并进入 AI 配置页）；复制成功显示「已复制」+「已复制到剪贴板，1.5 秒后恢复」。工具条状态切换不换位/不跳动。
   - `复制`：把选区原文写入剪贴板（`CF_UNICODETEXT`），显示「已复制」1.5 秒后恢复工具条原状态（不回读/还原剪贴板，不自动关闭）；工具条关闭时释放文本。
5. **长选区**
   - 上限 8000 字（按 Unicode 标量字符计数）。超过时工具条只提示「选区过长（上限 8000 字）」，不自动发送、不静默截断、不自动打开面板；保留关闭/外部点击收起。
6. **面板「去配置」**
   - 通过新增 `ShellToChild::OpenConfig`（或等价协议）让 `--panel` 子进程通知前端直接切到 AI 配置屏；面板未打开时先正常打开面板。
7. **测试与证据**
   - 单测：8000 字上限按字符计数、工具条/结果窗定位与工作区夹紧、按钮布局/命中、固定提示词与消息体不含历史/密钥、settings 默认/读写、协议 OpenConfig 往返与严格校验、Debug 不输出文本。选区控制器状态机与工具条/结果窗交互由 release 真机验收覆盖（无独立状态机单测）。
   - 真机 release 验收：托盘开关与持久化；真实应用 UIA 兼容性测试（至少涵盖记事本/浏览器/编辑器等可用目标，记录失败应用）；工具条无焦点、不改变剪贴板、Esc/外部点击收起；AI 搜索/翻译/总结流式结果（真实配置，D025）；未配置/错误/重试/复制状态；8000 字边界；`scripts/check.ps1` 退出 0 且 `CHECK OK`；`mem.ps1` 空闲/划词/结果态内存。
   - 证据截图放 `docs/shots/006a-*.png`，测试记录写 LOG/SPEC 验收记录。

## 不做什么
- 不做 006b：追问卡片、把选区发送到面板对话、写入会话历史、从划词结果继续对话。
- 不做朗读/发音 TTS（ISSUE-0018 deferred）；不做剪贴板捕获/剪贴板兼容模式（ISSUE-0019 deferred）；不做窗口固定/置顶开关（ISSUE-0020 deferred）。
- 不做 007 联网搜索、引用、抓网页；不接任何搜索 API；不新增翻译模型配置项；不内置免费翻译源/插件。
- 不做 Markdown 渲染、历史、导出、多选历史、结果编辑；不做 OCR、截图；不改现有对话/历史/配置/密钥/凭据/上传/截图行为（仅增加「去配置」导航）。
- 不把选区文本、提示词、结果、密钥写入日志、配置、历史、临时文件或仓库；不引入常驻新运行时；不把剪贴板作为默认兜底。

## 验收与证据方式
| # | 验收项 | 预期 | 证据 |
|---|--------|------|------|
| 1 | 托盘开关与持久化 | 默认关闭；勾选后开启，重启/关闭重开状态保持；不新增全局热键 | release 截图 + 重启日志/文件核对 |
| 2 | UIA 选区捕获 | 启用后在真实应用选中文本、松开鼠标出现工具条；空选区/点击不显示；不碰剪贴板 | release 截图 + 剪贴板前后核对 + 应用兼容性记录 |
| 3 | 工具条 | 选区上方 8px、按钮顺序 AI 搜索/翻译/总结/复制、无焦点；Esc/外部点击关闭；无「追问」 | release 截图 + 焦点/窗口样式核对 |
| 4 | AI 搜索/翻译/总结 | 使用当前配置流式显示；不写会话历史/不进面板；请求体无历史；日志无选区文本/提示/结果 | release 截图 + mock/单测 + 历史目录核对 + 日志检查 |
| 5 | 状态与错误 | 加载/错误重试/未配置去配置/复制成功 1.5 秒恢复；工具条不跳动 | release 截图（错误/未配置）+ 单测 |
| 6 | 长选区 | >8000 字提示「选区过长（上限 8000 字）」，不发送/不截断/不开面板 | 单测 + release 截图 |
| 7 | 隐私与释放 | 关闭即释放文本、取消请求；无日志/配置/历史/临时文件；剪贴板仅在点复制时改变 | 单测 + 日志/文件核对 + 进程行为 |
| 8 | 门禁与内存 | `scripts/check.ps1` 退出 0 且 `CHECK OK`；空闲/启用/结果态内存实测 | 门禁输出 + `mem.ps1` |

## 验收记录（2026-12-18，release，tag `slice-006a`）

环境：Windows 11，2560×1600 @150%，单屏；隔离测试目录 `%TEMP%\FloatLite-test-006a`（`scripts/test-launch.ps1 -Keep` 启动 release，真实 `config.json` 与 Windows 凭据管理器密钥，D025；测试后已恢复隔离目录配置）。真实应用：Windows 11 记事本（`RichEditD2DPT`）、Microsoft Edge（Chromium）。测试结束已退出测试实例；测试目录仅 `logs` / `config.json` / `selection.json`，无 `history`。

1. **通过 — 托盘开关与持久化**：悬浮球/托盘右键菜单（共用 `show_menu`）含可勾选「划词助手」；首次启用前默认关闭（无捕获、无工具条）；勾选后 `selection.json` 变为 `{"enabled":true,"version":1}`、日志 `selection: enabled`，拖选出现工具条；取消勾选后变为 `{"enabled":false,"version":1}`、日志 `selection: disabled`，拖选无工具条；`-Keep` 重启后保持关闭，菜单无勾选；再开启后保持开启并出现 ✓。未新增 `RegisterHotKey` 调用（仅原有 `Ctrl+Shift+Space`）。证据：`docs/shots/006a-tray-menu.png`、`006a-tray-menu-off.png`；日志与 `selection.json` 状态变化。
2. **通过 — UIA 选区捕获**：记事本与 Edge 中拖选文本，松开鼠标约 120 ms 后工具条出现（日志 `selection: captured chars=N`）；选中前将剪贴板设为哨兵 `SENTINEL-CLIPBOARD-DO-NOT-TOUCH`，选中后剪贴板仍为哨兵，未被复制/改写。仅实测这两个应用；Office / VS Code / 终端等未测，ISSUE-0019 保持 deferred。空选区不显示的工具条分支未单独做 release 截图证据（`capture` 返回 `Empty` 时不打开工具条）。证据：`LOG.md` 验收记录、`docs/shots/006a-*.png`。
3. **通过 — 工具条**：记事本/Edge 选区上方 8 逻辑 px（150% 下 12 物理 px：选区顶 472、工具条底 460）；按钮顺序 `AI 搜索 / 翻译 / 总结 / 复制`，无「追问」；点击后前台窗口仍为记事本（不抢焦点）；`WH_KEYBOARD_LL` 捕获 Esc（合成 `Shortcut("esc")` 也可关闭）、点击外部收起；点击工具条/结果窗按钮不触发重新捕获（日志无新 `captured`）；窗口 `WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` + `WM_MOUSEACTIVATE → MA_NOACTIVATE`。证据：`docs/shots/006a-result-search.png`、`006a-toolbar-copy.png` 等截图与日志。
4. **通过 — AI 搜索 / 翻译 / 总结**：使用真实配置（隔离目录 `base_url=https://maas.qianwenaiapi.com/compatible-mode/v1`、模型 `deepseek-v4.1-flash-1214`、密钥来自 Windows 凭据管理器）流式显示结果；AI 搜索基于模型知识回答（不接搜索 API）；翻译中文→英文、英文→中文均实测；总结输出中文摘要（对过短选区模型提示内容不完整，属模型输出）；未打开面板、未写会话历史（测试目录无 `history`）、日志无选区文本/提示词/结果（353 行日志检索无命中，仅 `selection: ai <action> started|done`）；单测固定请求体只含 `model` / 固定 `messages` / `stream:true`，无历史、无密钥。证据：`docs/shots/006a-result-search.png`、`006a-result-translate-en.png`、`006a-result-translate.png`、`006a-result-summarize.png`、`006a-result-streaming.png`。
5. **通过 — 状态与错误**：加载时工具条显示 spinner 与「…中…」，出现「可继续操作，结果见下方」，结果卡标题与正文流式出现；临时把隔离测试 `config.json` 的 `base_url` 改为 `http://127.0.0.1:9` 后，结果卡显示「AI 搜索失败 / 无法连接到接口地址」+「重试」+ ×；从备份恢复配置后点「重试」重新流式成功；删除隔离测试 `config.json` 后显示「尚未配置 AI / 填写接口地址、模型和密钥后可用」+「去配置」，点击打开面板 AI 配置页（工具条/结果卡已收起）；复制显示「已复制」+「已复制到剪贴板，1.5 秒后恢复」，约 1.5 s 后恢复四按钮 Normal；工具条位置不跳动。证据：`docs/shots/006a-result-error.png`、`006a-result-unconfigured.png`、`006a-open-config.png`、`006a-toolbar-copy.png`；状态切换由真机验证。
6. **通过 — 长选区**：Edge 页面选中 9000 个 `a`（`word-break:break-all` 单词），日志 `selection: captured too long chars=9000`；工具条只显示「选区过长（上限 8000 字）」，无 AI 请求、无面板、无历史，不截断不发送；8000 字边界按 Unicode 标量字符计数有单测（`selection_limit_is_exactly_8000_chars`、`limit_counts_chars_not_bytes`）。证据：`docs/shots/006a-too-long.png`。
7. **通过 — 隐私与释放**：测试日志检索选区文本（中文样例行、英文样例行、`floatlite-sel`、长串 `a`）均无命中；测试目录无历史/临时结果文件；选区不改变剪贴板，仅点「复制」写 `CF_UNICODETEXT`（写入后为选区原文）；关闭/Esc/外部点击/禁用时取消进行中的请求、隐藏窗口并 drop `ActiveSelection` 文本；一次性请求不读写会话历史；`SelectionSnapshot` 等 Debug 输出不暴露文本（单测）。未做堆级残留取证。
8. **通过 — 门禁与内存**：完整 `scripts/check.ps1` 退出 0 → `test result: ok. 103 passed`，release 构建 16.54 s，最终 `CHECK OK`（含 fmt / clippy / 前端 typecheck+build）。release 隔离实例内存（`mem.ps1` 采样，工具条/结果卡关闭后）：空闲壳（启用划词、无面板）1 进程、`webview2=0`，WorkingSet 21.59 MB / PrivateBytes 3.07 MB；工具条显示 21.61 / 3.09 MB；结果卡打开 27.79 / 4.30 MB（另一次 27.29 / 4.63 MB）。高于 005 空闲 11.53 / 1.71 MB，归因于 UIAutomation 与钩子/选区模块加载，记为观察项（未做长时间泄漏测试）。

已知偏差 / 小限制：
- 单测覆盖纯函数、settings、协议与 Debug 脱敏；选区状态机、UI 绘制/滚动、复制 1.5 s 恢复由 release 真机验收验证。
- 视觉稿的「轻阴影」未实现，工具条为 14 px 圆角 + 1 px 边框 + 白色半透明（alpha 246）；按钮 28 px、布局与选区上方 8 逻辑 px 已实现。结果卡为原生纯文本分行 + 右侧滚动条（支持滚轮滚动，不渲染 Markdown）。
- 选区贴顶、上方放不下时工具条回退到选区下方，caret 仍朝下（方向未翻转）；滚轮滚动依赖系统「非活动窗口悬停滚动」设置。
- 仅实测 2560×1600 @150% 单屏与记事本/Edge；多显示器、其它 DPI、Office / VS Code / 终端等未测。
- 系统自带选区工具条（记事本 Rewrite 按钮、Edge mini toolbar）可能遮挡我们的工具条；Edge 测试中拖选有时会额外打开 Bing 搜索标签页，关闭划词助手后使用同一自动化拖选仍可复现（判定为测试环境/Edge 行为，非本片代码触发），记入 `TROUBLESHOOTING.md`。

## 涉及文件
- 新增：`src/selection/mod.rs`（开关、钩子事件、状态机、调度）、`src/selection/capture.rs`（UIA 捕获）、`src/selection/ai.rs`（一次性流式请求）、`src/selection/settings.rs`（selection.json）、`src/core/selection.rs`（纯函数：限制/布局/提示词/消息体）、`src/ui/selection.rs`（原生工具条/结果窗）、`docs/issues/0018-*.md`、`0019-*.md`、`0020-*.md`、`docs/shots/006a-*.png`。
- 更新：`Cargo.toml`（Win32_UI_Accessibility、Win32_System_Ole 等 features）、`src/lib.rs`、`src/app.rs`（托盘菜单/事件/定时器/shutdown）、`src/events.rs`、`src/core/protocol.rs`、`src/panel_host.rs`、`src/panel_child.rs`、`src/ai/engine.rs`（如需复用错误映射/SSE 辅助，仅最小改动）、`frontend/src/App.vue`（`window.__floatliteOpenConfig`）、`SPEC.md`、`SLICES.md`、`LOG.md`、`TROUBLESHOOTING.md`、`README.md`、`docs/decision-log.md`、`docs/issues/README.md`。

## 风险 / 待确认
1. **UIA 兼容性**：不同应用/控件暴露 `TextPattern` 的情况不一；浏览器、编辑器可能需额外可访问性支持。本片只做 UIA 单路径，先完成真实兼容性测试并记录；是否增加显式「兼容模式」见 ISSUE-0019，不默认读剪贴板。
2. **全局低级鼠标钩子**：必须快速返回、只入队；钩子被系统超时移除时要能恢复或至少记录；不影响正常点击。Esc/外部点击依赖钩子或可见期轮询。
3. **无焦点窗口与输入**：工具条/结果窗不得抢走外部应用焦点；点击按钮仍要收到鼠标事件；多显示器/不同 DPI 下的选区坐标与工作区夹紧需实测。
4. **流式结果与性能**：原生 GDI 文本排版/滚动在长结果下需限流重绘；结果文本过长时的显示上限与滚动策略需在实测后定；不得阻塞消息循环。
5. **一次性请求并发**：与普通聊天共享配置/密钥，但不得共享 `active`/`history` 状态；切换动作、关闭、禁用、退出时取消请求并丢弃结果。
6. **「AI 搜索」预期**：006a 仅模型知识回答，用户可能期望实时联网；文档/界面明确提示，007 再补引用联网搜索。
