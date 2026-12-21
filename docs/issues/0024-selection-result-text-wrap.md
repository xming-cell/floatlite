# 0024 · 006c 结果卡正文与「结论」框长句右侧被裁切、换行错位

- 状态：已修复，待用户复测确认
- 来源：用户反馈 2026-12-21（截图 m01416）
- 关联切片：006c 小修（2026-12-21，独立提交）
- 严重度：中

## 现象

结果卡（用户截图是「总结」结果卡）的正文条目和底部「结论」框里，长句在卡片右边缘被裁掉一截，换行断点随之错位：下一行从缺失处之后继续，读者看不到被裁掉的文字。

## 复现 / 证据

- 环境（版本、构建类型、DPI、时间）：Windows 11 VM，slice-006c 修复版 release（含 ISSUE-0022/0023 修复，commit `1305c96`），2026-12-21 用户自测。
- 步骤：划词「总结」→ 结果卡完成态 → 观察正文条目与底部「结论」框的长句。
- 实际结果：
  - 第一条要点：“残留的 25–40 ms 尖峰源于 VM 调度噪声，测试时 VM 系统 CF…”在卡片右缘被截断，下一行是“值高达 86%。”；
  - 结论框：“结论 修复显著降低了阻塞延迟，剩余微秒级尖峰是 VM 高负…”在右缘被截断，下一行是“的调度噪声，不影响整体改善效果。”；
  - 文字未缺行但被裁掉的部分不可见，分行位置与内容不匹配。
- 期望结果：正文条目与结论框的长句都在卡片内容宽度内正确换行，不丢字、不越界，续行从正确断点继续。
- 日志 / 截图 / 测量数据：用户截图已存 `docs/shots/006c-0024-wrap-clipped.png`（415×357 预览；header 显示「总结」+「严格选区」，正文四条要点 + 结论框 + 底部追问输入框）。

## 根因

`src/ui/selection.rs` 的折行用的是启发式 `estimate_width`（CJK 按字号、拉丁 0.55–0.58×字号、数字/大写/粗体实际更宽），而实际绘制用 GDI `DrawTextW` 真实字宽；累计宽度超出内容宽后右侧被裁。

## 修复（2026-12-21）

- `src/ui/selection.rs`：新增按 DPI 缓存的 GDI 测量 `TextMetrics`（`CreateCompatibleDC` + `DrawTextW(DT_CALCRECT|DT_SINGLELINE|DT_NOPREFIX)`，`Drop` 里 `DeleteDC`）+ `measure_width(dpi, font, text)` / `token_width(...)`；创建失败回退旧 `estimate_width`。`wrap_runs`、`compute_layout`、`card_height_logical`、Builder（paragraph / bullet / action button / chip / title / lang row）全部改按真实字宽折行与排版，正文与结论框最大宽 `(width - indent - 2.0).max(24.0)`。
- 单测：`wrapped_summary_lines_fit_measured_content_width`（96/120/144/192 DPI 每行测量后不超出内容宽）、`wrap_runs_splits_long_bold_latin_by_measured_width`（BodyStrong 长串 W 按测量宽度分行）。
- 实测（2026-12-21，release，VM 2258×1360@96 DPI，真实配置）：记事本 3 行 210 字选区 → 总结结果卡，5 条要点 + 结论框全部在内容宽内正确换行、右侧无裁切；截图 `docs/shots/006c-0024-wrap-fixed.png`、卡片裁剪 `docs/shots/006c-0024-wrap-fixed-card.png`。
- 门禁：完整 `scripts/check.ps1` → 136 tests passed，`CHECK OK`。

## 验收 / 关闭条件

总结 / 翻译 / 搜索 / 追问等含长句的结果在 VM release 中显示时，正文与结论框按内容宽度换行、无右侧裁切与缺字；截图对照并记录实测。

## 处理记录

- 2026-12-21：用户复测 006c 修复版后反馈并截图；已与用户确认现象为“长句右侧被裁切，换行断点错”；建档，暂不修代码。
- 2026-12-21：用户批准开工修复；完成真实字宽折行 + 单测 + VM release 实测（见上）。等待用户复测确认后删除本文件与索引项。