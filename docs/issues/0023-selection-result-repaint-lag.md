# 0023 · 006c 结果卡重绘卡顿：生成中移动鼠标 / 悬停右上图标

- 状态：open（修复完成，待用户复测）
- 来源：用户反馈 2026-12-21（m02864 第 2、3 点；图2 为结果卡右上图标区）
- 关联切片：006c（划词结果卡）；后续 006d 会在 header 增加朗读按钮
- 严重度：高（交互卡顿；且低层鼠标钩子在主线程时可能影响整个桌面鼠标输入）

## 现象

- 用户报告：选中文字并选择 AI 搜索 / 翻译 / 总结等动作后，在生成文字过程中移动鼠标会变得很卡。
- 用户报告：结果输出完成后，鼠标经过结果卡右上角的复制 / 重转 / 关闭图标（图2）时会变得很卡。
- 用户图2 仅包含这三个图标（`docs/shots/006c-feedback-header.png`）；具体触发范围（是否全屏移动都卡、是否仅进入/离开时卡）待用户复测确认。
- 本次未在 VM 复跑：2026-12-21 15:05 连接 `10.169.167.73:8000` 超时。以下为代码审查得到的疑似根因，尚未用计时/性能采样确认。

## 复现 / 证据

- 环境：用户主机，006c release（tag `slice-006c`）；用户未提供 DPI / 系统缩放；VM 当前不可达。
- 步骤：选词 → 点击工具条动作 → 生成期间移动鼠标；或等结果出现后把鼠标移入/移出结果卡 header 的复制、重转、关闭按钮。
- 实际：鼠标移动明显卡顿（用户描述）。
- 期望：生成中与悬停时鼠标、卡片均保持流畅，不阻塞系统鼠标输入。

### 排查线索（疑似根因，待实测确认）

1. 每次结果卡重绘都全量重建并做逐像素软件阴影：`paint_result`（`src/ui/selection.rs:2149-2186`）每次 `Layer::new`（`src/ui/selection.rs:1385-1464`）重造 DIB、18 个 `HFONT` 并清屏；`present`（`src/ui/selection.rs:1855-1928`）对整个画布逐像素计算 3 个圆角 SDF + 每条阴影一次 `norm_cdf`（`src/ui/selection.rs:1868-1900`，阴影循环 1876-1883，`norm_cdf` 1841-1843），再 `UpdateLayeredWindow`。结果卡最大 420×560 逻辑像素（`src/core/selection.rs:24,30`），加阴影边距 `RESULT_SHADOW_MARGIN`（`src/ui/selection.rs:81` = 40,32,40,52），96 DPI 下画布最大约 500×644 ≈ 32 万像素，每像素 3 次 SDF + 2 次 exp。
2. 流式期间每个 SSE delta 都触发完整 `render()`：`on_delta`（`src/selection/mod.rs:987-1012`）在 1011 行调用 `self.render()`；`render`（`src/selection/mod.rs:1091-1126`）重新构图、计算位置，`show_result`（`src/ui/selection.rs:3571-3635`）再次 `compute_layout`（3584）、`SetWindowPos`（3618）、`sync_edit`（3634）、`repaint_result`（3635）。同时 80ms 的 UI 定时器（`src/selection/mod.rs:46` `UI_TICK_MS=80`，1076 `SetTimer`）在 `tick`（`src/ui/selection.rs:3802-3836`）里对 Loading/Streaming 卡片再强制 `repaint_result`。生成期实际为「每个 delta + 最多 12.5 次/秒」全量重绘。
3. 悬停触发的重绘：结果窗 `WM_MOUSEMOVE` 中 `hover` 变化即 `repaint_result`（`src/ui/selection.rs:3060-3097`），`WM_MOUSELEAVE` 同样重绘（3100-3112）。鼠标横跨复制/重转/关闭会触发多次完整重绘；每次成本与上面相同。结果卡静止时不会重绘，鼠标经过 header 才触发，与第 3 点现象吻合。
4. 全局低层鼠标钩子安装在主线程：`SetWindowsHookExW(WH_MOUSE_LL, ...)`（`src/selection/mod.rs:746-747`；回调 185-208）。鼠标移动虽然不产生业务动作，但每个鼠标输入都要经安装线程的钩子回调；主线程被重绘/布局占满时，整个系统的鼠标输入都会延迟，与第 2 点「生成中移动鼠标卡」吻合。
5. 结果卡高度随流式文本增长（`compute_layout` 最大 560 逻辑 px），每个 delta 都可能改变卡片 rect 和滚动，使 `SetWindowPos` + 重绘成本进一步上升。

（注意：以上未做实际耗时测量；需要在 VM / 目标机用计时日志或 CPU/输入延迟采样确认，再定修复方案。）

## 当前处理

仅建档，未改任何产品代码（用户 2026-12-21 要求先记录，复测后再定）。修复方向候选（未实施）：结果卡缓存静态层与阴影、仅更新变化区域；流式与悬停重绘按帧合并/节流，避免每个 delta 全量布局与重建 GDI 对象；把低层鼠标钩子与 UI 重绘解耦（独立线程只做轻量入队），降低主线程阻塞对系统鼠标的影响。修复前先补可复现的耗时/延迟测量。

## 验收 / 关闭条件

- VM release（D027）真实配置下：流式生成期间移动鼠标无肉眼可见卡顿，悬停/移出 header 三个图标无卡顿；
- 记录重绘耗时 / 主线程 CPU / 鼠标延迟等测量数据与内存（沿用 `scripts/mem.ps1`）；
- 不回归 006c 已验收行为（工具条 4 按钮、结果卡、底部追问、无焦点、不读剪贴板、日志无正文）；
- 完整 `scripts/check.ps1` 退出 0 且输出 `CHECK OK`；
- 用户复测确认。

## 处理记录

## 实测与修复（2026-12-21，VM release，2258×1360@96 DPI，真实配置 + Windows 凭据）

### 基线（slice-006c release，tag `slice-006c`，guest pid 6544）
- 复现：记事本拖选样句 → 点 AI 搜索，流式约 3.1 s；生成期间注入鼠标、以 `SendMessageTimeout(result, WM_NULL)` 采样主线程响应。
- 鼠标注入延迟：stream p95 316 ms / max 321 ms；悬停 header「停止」p95 326 ms；主线程响应整体 p95 15.6 ms、stream max 1014.3 ms（超时）、>20 ms 15 次 / >50 ms 3 次 / >100 ms 2 次。
- 进程 CPU：user 3.95 s + sys 5.83 s（全程 3.85 s），peak 190%；容器/Hyper-V 统计 sys peak 455.7%。
- 主机微基准（临时 test，后删除）：`present` 逐像素阴影 24.66 ms/帧；`Layer::new` 0.79 ms；`draw` 0.73 ms/卡。
- 根因确认：`present` 每像素对 3 个圆角 + 每条阴影算 `norm_cdf`；每个 SSE delta + 80 ms tick 全量重建 DIB/字体/阴影并重绘；`WH_MOUSE_LL` 钩子装在主线程，重绘阻塞整个桌面鼠标输入。

### 修复
- `src/ui/selection.rs`：`PaintBuffer` 复用内容 DIB / 输出 DIB / `FontSet` / `ShadowMask`（cov + outside 覆盖率表，仅在尺寸/DPI 变化重建）；`present` 改为按预计算表合成，不再逐像素求 exp；流式高度增长时只重算底部受影响行（`ShadowMask::rebuild_rows`，3.5σ + 2 px 截止），内容只清活动行；`round_border` 只画四边带；卡片底/工具条底改用它。`ShadowMask` 增量行复用有单测 `ui::selection::tests::shadow_mask_incremental_rows_match_full_build`。
- `src/selection/mod.rs`：`WH_MOUSE_LL` / `WH_KEYBOARD_LL` 钩子移至独立线程（自带消息循环），回调只入队并 `PostThreadMessageW` 唤醒主线程；流式 delta 不再每个同步全量重绘，改为脏标记 + UI 定时器（80 ms）合帧；悬停 repaint 跳过无变化。
- 视觉修复（ISSUE-0022）的软件 SDF 灰阶 AA 同时影响重绘成本，最终一并复测。

### 修复后（去插桩最终 release 2145792 B，pid 14264）
- 流式：edit 出现 2.07 s，stream_end 2.77 s；结果卡高度 256 → 644（全量到 560 逻辑 + 阴影）。
- 鼠标注入延迟：stream n=19 mean 11.97 / p95 36.22 ms（基线 316 ms）；stream-close p95 29.71；stream-stop p95 25.50；done-close p95 6.06；done-copy p95 8.0；done-retry p95 10.72。
- 主线程响应 `WM_NULL`：n=312 p50 0.92 / p95 8.45 / p99 31.87 / max 41.07 ms；stream 阶段 p95 26.07 / p99 39.82；>20 ms 7 次、>50 ms 0 次、>100 ms 0 次（基线 max 1014 ms 超时）。
- 进程 CPU：user 0.31 s + sys 1.08 s，mean 7.8% / peak 183.1%（基线 user 3.95 + sys 5.83）。VM 系统负载高（mean 86.7%、peak 509.8%）属测试机噪声；插桩日志显示典型帧 total 1.5–10 ms、最大 35.7 ms（VM 调度尖峰）。
- 内存（结果卡完成态）：WorkingSet64 33,873,920 B（~32.3 MB），Private 13,803,520 B（~13.2 MB），Handles 380。
- 视觉/行为未回归：结果卡正文不裁切、header 三图标正常、composer 可见；日志无正文；无残留面板进程。
- 门禁：完整 `scripts/check.ps1 -SkipInstall` 退出 0，134 tests passed，`CHECK OK`（release 23.96 s）。

### 备注
- 记录「鼠标注入延迟」受 VM 调度影响大（同机系统 CPU 基线已 ~86%），但相对基线 316–1014 ms 的阻塞已消除。
- 待用户复测：真实桌面生成中移动鼠标、悬停 header 三图标是否流畅。

## 处理记录

- 2026-12-21：按用户反馈建档（m02864 第 2、3 点）；未改代码。代码审查发现结果卡全量逐像素重绘、流式每个 delta 重绘、悬停重绘与主线程低层鼠标钩子叠加，待 VM 实测确认。
- 2026-12-21：VM 实测确认基线（stream 鼠标 p95 316 ms、主线程 max 1014 ms 超时）；实施重绘缓存/合帧/钩子独立线程与增量阴影优化；最终 release 复测通过（鼠标 stream p95 36 ms、主线程 p95 8.45 ms、无 >100 ms），等待用户复测确认。

