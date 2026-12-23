# SPEC · 010 划词工具条收起与结果卡固定/关闭

> 状态：完成（2026-12-23，tag `slice-010`）。本片是用户 2026-12-23 五项体验改进的第 3 项；范围取自 `SLICES.md` 010 行，不顺手扩片。

## 为什么

划词后点击别处/切换窗口/删除选区时，工具条还留在屏幕上抢视线；结果卡已经生成却会被一次外部点击一起关掉，想对照看原文时无法保留。需要：选区没了工具条自动收起、已出的结果卡保留；结果卡可以固定，固定后外部点击不关；同一时间只有一张结果卡，新划词替换旧卡。

## 做什么（只做这些）

1. 选区消失时自动收起工具条：选中文字被删除/剪切、选区折叠或消失、前台窗口切到别的窗口（含切换到大屏面板等非划词 UI 的本进程窗口）。检测方式：
   - 鼠标在工具条/结果卡外部按下（含右键）沿用钩子即时处理；
   - UI tick（80ms）轮询 `GetForegroundWindow`，与选区建立时的目标窗口比较；本进程的划词 UI 窗口（工具条/结果卡/声音菜单/composer）获焦时先不判定；
   - 同一目标窗口前台时，每 400ms 在短命线程用 UIA `GetFocusedElement` → 父链 `TextPattern.GetSelection()` 核对当前选区文本与建立选区时的文本（不读剪贴板、不写文本到日志）；仅当确认选区已空/已变时收起工具条；UIA 读取不可用或本进程窗口获焦时不误收。
2. 已显示的结果卡在工具条收起后保留：位置、内容、生成中的流式回答/朗读/复制状态都不受影响。没有结果卡（`Mode::Normal` / `TooLong`）时收起工具条等价于结束本次划词（清掉 active）。
3. 结果卡增加「固定」按钮（图标按钮，放在关闭按钮左侧；所有卡型都有）：点击切换固定/取消固定，固定态图标高亮为强调色；固定状态不改 `card_identity`，切换时不重置滚动与 hover。
4. 外部点击语义：默认（未固定）左键/右键按下在工具条与结果卡之外 → 整组关闭（保持现有）；固定后外部按下 → 只收起工具条，结果卡保留，不停止朗读/生成。固定或未固定时，「关闭」按钮与 Esc 都关闭整组。
5. 新划词替换旧卡：`begin_selection` 清掉旧卡（含固定态、工具条隐藏态）并显示新工具条；同一时间只有一个结果窗/一张卡。
6. 不改工具条按钮、结果卡内容/布局（除新增固定按钮让标题/chip 让位）、追问 composer、卡片尺寸与定位算法；不动 011/012。

## 不做什么

- 不做多张结果卡堆叠、历史结果列表、拖动卡片/工具条、卡片位置记忆。
- 不改划词捕获的来源（仍只 UIA、不读剪贴板）、不新增常驻进程/依赖/线程（UIA 核对沿用现有短命线程模式）。
- 不做固定状态持久化（关闭/新划词即清）；不改面板结果卡（本片仅划词结果卡）。

## 验收与证据方式

- TDD：先补失败单测（外部点击/选区消失/固定切换的纯状态语义；固定按钮布局在所有卡型存在且位于关闭左侧；验证文本比较），再实现；最终 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、完整 `scripts/check.ps1` 退出 0 且 `CHECK OK`。
- 交互实测（Windows 11 VM 优先）：记事本/Edge 划词出工具条与结果卡；删除/剪切选中文字 → 工具条收起、结果卡保留；切换窗口 → 工具条收起、卡保留；未固定点外部 → 全部关闭；固定后点外部 → 只收工具条、卡保留；Esc / 关闭按钮 → 固定卡也关闭；新划词 → 旧卡被替换；有卡时点击工具条/卡内按钮不误收；固定态视觉可见；日志无选区文本。
- 记 `scripts/mem.ps1` 空闲/工具条/结果卡内存并与 006c 基线比较；证据截图放 `docs/shots/010-*.jpg`，完成记录写入本文件、`LOG.md`、`SLICES.md`、`AGENTS.md`，并 commit + tag `slice-010`。

## 涉及文件

- Rust：`src/selection/mod.rs`（状态、窗外点击、选区消失、定时核对、固定切换、render）、`src/selection/capture.rs`（UIA 选区核对 worker）、`src/ui/selection.rs`（引脚图标/按钮/高亮、`hide_toolbar`、`owns_window`、`CardView.pinned`）、`src/events.rs` 如需新事件。
- 文档：`SPEC.md`、`SLICES.md`、`LOG.md`、`AGENTS.md`、`README.md`、`docs/shots/`、`TROUBLESHOOTING.md`（新坑）。

## 风险

- UIA 核对频率与误收：只核对同一目标窗口前台时；UIA 失败/不可用视为未知不收起；比较前 trim 规整换行；本进程 UI 窗口前台不核对。
- 固定后外部点击只隐工具条，`contains_point` 不再包含工具条区域；之后再次外部点击卡片（未固定状态）仍可关闭，符合“默认外部关闭”。
- 前台窗口检测需忽略本进程划词 UI 的 composer 抢焦点，否则输入追问时会把工具条误收。
- 核对 worker 与选区捕获/新划词并发：沿用 `capture_seq` 丢弃过期结果，新划词/关闭时复位 inflight 状态。

## 验收记录（2026-12-23 完成，tag `slice-010`）

- 单测 / 门禁：新增 7 项单测（`outside_click_closes_unpinned_and_keeps_pinned_card`、`selection_loss_hides_toolbar_and_keeps_only_existing_card`、`pin_toggle_keeps_streaming_and_card_content`、`selection_check_debug_hides_text`、`every_card_kind_has_pin_button_left_of_close`、`card_identity_ignores_pinned_state`、`selection_text_comparison_normalizes_line_endings_and_whitespace`）；TDD 先落失败测试（`cargo test --no-run` 30 个编译错误）再实现。`cargo test` **185 passed / 0 failed / 1 ignored**；`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、完整 `scripts/check.ps1` 退出 0 → `CHECK OK`。
- 实现概要：`src/selection/mod.rs` 增加 `pinned` / `toolbar_hidden`、`has_card` / `toggle_pin` / `outside_click` / `selection_lost`、`SelectionCheck` 事件与 400ms UIA 核对调度、80ms tick 前台窗口判断（本进程划词 UI 窗口获焦不误判）、新划词清旧卡；`src/selection/capture.rs` 增加短命线程 `spawn_selection_check`（`GetFocusedElement` → 父链 `TextPattern.GetSelection()`，文本比较前 trim 并规整 CRLF，不读剪贴板、不写日志），UIA 不可用返回未知；`src/ui/selection.rs` 所有卡型头部 Close 左侧增加 Pin（`HeaderIcon::Pin` / `SelectionResultClick::TogglePin`，固定态强调色）、`hide_toolbar`、`owns_window`；`pinned` 不进入 `card_identity`。
- VM 交互实测（Windows 11 VM，release，2258×1360@96 DPI，记事本 `010.txt`）：
  - 划词出工具条；Delete / Ctrl+X 删除或剪切选区 → 工具条收起（有结果卡时卡保留）；右箭头折叠选区 → 工具条收起、卡保留；Alt+Tab 切窗 → 工具条收起、卡保留（`010-selection-lost.jpg`、`010-delete-keeps-card.jpg`、`010-window-switch.jpg`）。
  - 未固定时左键/右键点工具条与卡外 → 整组关闭（`010-unpinned-outside.jpg`、`010-rightclick-outside.jpg`）；固定后外部左键 → 只收工具条、卡保留（`010-pinned-outside.jpg`）；固定态 Pin 图标强调色高亮（`010-pinned.jpg`）；固定后卡内 Close 与 Esc 仍关闭整组。
  - 新划词替换旧卡（旧工具条/旧卡消失，只出现新工具条与新卡）；有卡时点工具条「复制」→ 工具条与卡均保留、按钮 hover 可见（`010-toolbar-click.jpg`）；点卡内按钮不误收。工具条/加载卡/失败卡证据：`010-toolbar.jpg`、`010-loading.jpg`、`010-pinned.jpg`。
  - VM 中 AI 请求超时（无响应头/首字），卡片以加载态与「翻译失败 / 请求超时 / 重试」失败态验收；固定态在生成中流式期间保留由 `pin_toggle_keeps_streaming_and_card_content` 单测覆盖。
- 隐私：guest 日志搜索选区文本（`quick brown`、`toolbar hides promptly`、`additional words`）0 命中；日志只含 captured chars、ai translate started/timing/failed 等长度/耗时信息。
- 内存（`scripts/mem.ps1`，guest 重启 fresh 实例，避免 allocator 保留干扰）：空闲 1 进程 / 0 WebView2，WS 11.82 / Private 1.98 MB；工具条 20.91 / 4.03 MB；结果卡 28.02 / 8.46 MB。同 guest 006c 基线：空闲 11.15 / 1.68、工具条 19.78 / 3.19、结果卡 25.80 / 4.16 MB（工具条/卡 Private 分别 +0.84 / +4.3 MB，WS 仍低，记作观察项）。
- 文档：`SPEC.md`、`LOG.md`、`SLICES.md`、`README.md`、`AGENTS.md`、`docs/FILEMAP.md`、`TROUBLESHOOTING.md`，证据 `docs/shots/010-*.jpg`。
- 偏差 / 遗留：VM 仅实测记事本，未测 Edge；未实际验证流式生成中固定（网络超时）；固定/隐藏细节均以单测覆盖。Alt+Tab 后记事本仍在屏幕上，只验证了工具条隐藏与卡保留。结果卡高度随内容状态变化（加载/失败）。Private 增量未进一步归因，可能来自 400ms UIA 核对短命线程 COM/allocator 保留或请求缓冲；不改本片设计。
