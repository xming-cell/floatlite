# SPEC · 008 对话视觉重做

> 状态：已完成（tag `slice-008`，2026-12-23）。当前没有进行中的切片；下一片 009 开工前将本文件重写为 009 一页纸（见 `SLICES.md` 顶部）。编号调整：用户 2026-12-23 的体验改进优先，占 008–011；原 008「工具调用最小集」顺延为 012。

## 为什么

用户 2026-12-23 反馈对话布局粗糙：用户与 AI 区分不明显、文字分布不美观（m00663 / m00711）。经确认的方案（m00738 / m00739）：AI 回复不套气泡、背景跟随项目自身画布（不是纯白）；用户消息右对齐气泡、去掉「你」；正文放大到约 15px、行高约 1.7，标题 / 加粗 / 段间距 / 列表 / 代码块整体向豆包看齐；对话区左右留白加大；输入区、顶栏、状态栏密度统一；操作行悬停显示。本片是五项中的第 1 项，跟随既有浅骨架与视觉基线，不改消息/历史数据，也不改 Rust 引擎。

## 做什么（只做这些）

1. 用户消息：去掉每条的「你」标签；右对齐、按内容收紧的气泡（`fit-content`、最大 82%）；加大气泡底色与画布的对比；内边距 10/14，正文 15px / 1.55，圆角 `18px 18px 4px 18px`；图片消息和「保存图片」入口保留。
2. AI 消息：不套背景（`transparent`，跟随 `.panel` 的 `--canvas-gradient` + `--canvas`，绝不落到 `--surface` 纯白）；去掉每条的 mark + FloatLite 标头，正文全宽；时间移到操作行右侧，平时隐藏、悬停显示。
3. 正文排版：15px / 1.7、`--text`；`strong/b` 700；补齐 h1–h4（22 / 20 / 17 / 15px）与段间距 12px；列表缩进 22px、条目间距 4px；行内代码 13px、代码块 pre 12.5px / 1.65；引用、分隔线、表格按 15px 正文重排。
4. 间距与操作：对话区左右 18px、上下 18/10；用户气泡上间距 14px，AI 回复上间距 22px；操作行 12px、弱化配色、悬停或键盘 focus-within 显示；`hover: none` 时始终显示以保证可发现。
5. 周边密度：输入框字号 15px、最小高度 46px；输入区、标题栏、状态栏统一 18px 水平留白；不改标题栏高度、图标规格和已有交互。

## 不做什么

- 不做图片点击预览、复制图片、另存为（009）；不改保存图片行为。
- 不做来源行内标注、检索状态行、搜索智能化（011），也不动划词工具条/结果卡（010）。
- 不改历史 / 配置 / 空态整体布局；不改消息、历史 JSON、Rust 引擎或 AI 请求；不引入新字体、主题或常驻依赖。

## 验收与证据方式

- `pnpm --dir frontend build`、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、完整 `scripts/check.ps1` 退出 0 且输出 `CHECK OK`。
- 主机 release（或 `--dev-url` debug）真实会话截图：用户右对齐气泡无「你」、AI 无气泡且背景与画布一致、正文约 15px、标题/加粗/段落/列表/代码块重排、对话区留白；补一张流式或悬停状态验证操作行。
- 记录面板内存（`scripts/mem.ps1`）并与最近基线比较；本片预期无 Rust 层变化，若数值异常波动先排查。

## 涉及文件

- `frontend/src/components/ChatView.vue`（模板与局部样式）
- `frontend/design/kit.css`（消息、输入区、标题栏/状态栏留白）
- `frontend/design/tokens.css`（聊天字号/行高、用户气泡底色与圆角、输入高度）
- `frontend/src/App.vue`（Markdown 链接/全局样式必要微调）
- 文档：`SLICES.md`、`AGENTS.md`、`README.md`、`LOG.md`、`TROUBLESHOOTING.md`、`docs/issues/*` 中当前 008 引用

## 风险

- 气泡底色加深、正文放大后 420px 面板的可读性与信息量变化；需用真实回答检查长文、长列表、长代码块是否横向溢出。
- 操作行只在悬停出现可能降低可发现性；需保留 `focus-within` 与 `hover: none` 回退，并用键盘 Tab 验证。
- 去掉 AI 标头后仅靠左对齐 / 气泡差异区分角色；需以截图确认仍清晰。
- `.msg-body` 是 MarkdownBody 共享类，改样式不要破坏代码复制按钮、链接点击区域和搜索后的引用样式（当前为普通 `.md-link`）。

## 实现结果（2026-12-23）

- 用户消息（`frontend/src/components/ChatView.vue` / `frontend/design/kit.css`）：删除「你」标签；气泡改为 `fit-content`、`max-width: 82%`、右对齐，内边距 10/14，底色 `--surface-user: #D9EAE3`，圆角 `18px 18px 4px 18px`，正文 15px / 1.55；图片消息与「保存图片」入口保留。
- AI 消息：删除每轮 mark + `FloatLite` 标头；`.msg-ai` 背景 `transparent`，没有白色面；正文 `.msg-body` 15px / `--lh-chat: 1.7`、`--text`；`strong/b` 700；补齐 h1–h4（22 / 20 / 17 / 15px，h1/h2 用宋体展示字，h3/h4 用正文字体）；段落 12px、列表 22px / 条目 4px、行内代码 13px、代码块 12.5px / 1.65、表格 13px。
- 时间移入 `.msg-actions` 右端；操作行默认隐藏、`AI 消息 :hover` 或 `:focus-within` 显示，`@media (hover: none)` 始终显示；操作行保留高度，避免悬停时布局跳动。
- 对话区左右留白 18px（`ChatView.vue` scoped），输入区 / 标题栏 / 状态栏水平留白统一 18px；输入框 15px、`--composer-h: 46px`，输入区高度随内容增长的上限未改。
- `frontend/src/App.vue`：Markdown 链接下划线改为 `--accent-line`、3px offset，hover 恢复 accent。
- 无 Rust 代码 / 历史 JSON / 搜索逻辑改动；未改图片预览、划词与工具调用。

## 验收记录（2026-12-23）

- 门禁：完整 `scripts/check.ps1` 退出 0 → `CHECK OK`；Rust 测试 **173 passed / 0 failed / 1 ignored**，doc-tests 0；release 构建 28.19s。`pnpm --dir frontend build` 退出 0（dist 289.87 kB / gzip 99.49）。
- 视觉 / 交互（host，release 测试实例及 debug 内嵌当前 dist 的真实供应商会话）：用户气泡右对齐、无「你」；AI 回复无气泡、背景与 `.panel` 画布一致（不是纯白）；15px 正文、标题层级、加粗、列表、引用、代码块、表格与行内代码均实测；悬停显示操作行，移开隐藏；`Shift+Tab` 聚焦「重新生成」时 `focus-within` 显示操作行且 focus ring 可见；420×600 面板内无横向溢出。
- 证据：`docs/shots/008-chat-overview.png`、`docs/shots/008-chat-hover-actions.png`、`docs/shots/008-chat-table.png`、`docs/shots/008-chat-focus.png`（均为桌面截图按面板区域裁剪）。
- 内存（host release，`scripts/mem.ps1`）：面板打开 8 进程 WS 500.33 MB / Private 247.05 MB（6 个 `msedgewebview2`）；`--panel-idle-seconds 2` 隔离实例：空闲壳 1 进程 WS 12.71 / Private 1.96 MB，打开 8 进程 WS 496.07 / Private 244.16 MB，关闭 5s 后 1 进程 WS 14.38 / Private 2.13 MB、`webview2=0`。host 与 guest（006c 基线面板 323.24 / 94.55 MB、空闲 11.15 / 1.68 MB）不可直接比较；数值仍由 WebView2 主导，ISSUE-0001 继续 open。
- 偏差 / 限制：本片未在 VM 实测——VM 未运行，且仓库无 `vmctl.ps1`、主机未找到 `vmrun.exe`；视觉与内存均在 host 完成。实现 h3 取 17px（本文件已同步）；标题栏 / 状态栏未改高度与图标，只统一水平留白并放大输入区字号。AI 标头删除后角色区分依赖左对齐正文与右对齐气泡（截图已确认）。
- 遗留：009 图片预览/复制/另存、010 划词工具条/结果卡、011 搜索智能化与行内来源、012（原 008）工具调用。
