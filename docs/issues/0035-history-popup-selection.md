# 0035 · 打开历史对话/历史列表时自动弹出划词助手

- 状态：in-progress
- 来源：用户报告（2026-12-27）
- 关联切片：017
- 严重度：中（面板内操作被工具条遮挡/打断）

## 现象

启用划词助手后，在 FloatLite 面板里打开历史入口或点开历史对话时，划词助手工具条会自动弹出。

## 复现 / 证据

- 环境：用户实际使用（2026-12-27）；VM release 2026-12-27 复现。
- 步骤：启用划词助手 → 打开面板 → 点历史入口（随后点历史对话）。
- 实际结果：FloatLiteSelectionToolbar2 在历史列表上方可见；日志 `selection: captured chars=2 context_before=9 context_after=0`；UIA FocusedElement 为面板 Document，其 TextPattern 选区非空。
- 期望：面板自身窗口内的点击不触发划词捕获；面板外其他应用划词保持正常。
- 代码定位：`src/selection/mod.rs::handle_mouse` 对全局 LeftUp 都 `schedule_capture`，未排除 FloatLite 壳/面板窗口；`src/selection/capture.rs::capture_at` 会把覆盖点击点的 FocusedElement（WebView2 Document 覆盖整个面板）作为候选，若其选区非空就 `begin_selection` 显示工具条。

## 当前处理

2026-12-27 开 017：在 VM 复现并修复；排除点击落在 FloatLite 自身窗口（壳 pid / 面板顶层类 `FloatLitePanel`）上的划词捕获。

## 验收 / 关闭条件

VM release：打开面板点历史入口/多条历史对话重复 ≥3 次不自动弹出工具条/结果卡；外部记事本划词、翻译/总结、结果卡追问中文输入与提交仍正常；`scripts/check.ps1` → `CHECK OK`；验证后删除本文件并更新索引/水位。

## 处理记录

- 2026-12-27：用户报告；VM 复现（点历史图标 → 工具条出现 + `selection: captured chars=2`）；开 017。
