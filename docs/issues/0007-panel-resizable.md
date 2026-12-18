# 0007 · 面板需要可自由放大缩小

- 状态：fixed
- 来源：用户需求（2026-12-17 23:39，Q8）
- 关联切片：004 前置（已完成，待用户验收）
- 严重度：中

## 现象 / 缺口

用户提出面板应具备自由放大、缩小能力。现状面板是固定 420×600 逻辑像素（144 DPI 下 630×900），没有边缘/角落缩放热区，也不能记住自定义尺寸。

## 证据

- `src/core/layout.rs:9-21` 固定 `PANEL_WIDTH=420` / `PANEL_HEIGHT=600`，`panel_size(dpi)` 仅按 DPI 缩放。
- `src/panel_child.rs:116-130` 窗口样式为 `WS_POPUP | WS_CLIPCHILDREN`，无 `WS_THICKFRAME`；`prepare()`（`src/panel_child.rs:372-392`）每次按传入 rect 重设尺寸；当前只有标题栏拖动移动，没有缩放手势。
- 002 视觉稿的窗口尺寸也是 420×600，因此这是新增交互范围，需补设计约定。

## 期望（已确认）

- 拖动任意边缘 / 角落可调整大小；消息区与输入区随尺寸自适应。
- 记位置同时记尺寸，关闭/重开后恢复，重启应用后保留；换 DPI/显示器时限制在工作区并夹回可见区域。
- 最小尺寸逻辑 360×480；最大不超过当前显示器工作区；保留 20px 圆角与现有标题栏视觉。

## 当前处理

已实现（2026-12-18，D018）。窗口加 `WS_THICKFRAME`，`WM_NCCALCSIZE` 返回 0 去掉非客户区；`WM_GETMINMAXINFO` 限制最小 360×480 逻辑像素、最大当前工作区；前端 8 个边缘 / 角把手经 IPC `resize` + `edge`（`n/s/e/w/ne/nw/se/sw`）触发系统尺寸循环；`WM_SIZE` 重算 20px 圆角区域。`WM_EXITSIZEMOVE` 后按工作区 live clamp 并上报几何，位置 / 尺寸写入 `panel.json`（见 ISSUE-0006）。快窗 QW-1/QW-3 与面板共用同一 rect。

## 验收 / 关闭条件

- 100% / 150% DPI 下四边与四角均可缩放；达到最小尺寸后不再缩小；内容和按钮不重叠。
- 关闭/重开与应用重启后尺寸与位置均保留；越界时夹回可见工作区。
- 快窗加载态与失败态跟随同一尺寸；`scripts/check.ps1` 通过；记录内存对比。
- 状态 `fixed`，待用户验收后 `closed`；100% DPI 实机缩放未测（96 DPI 数学由单测覆盖），144 DPI 8 个把手已实测。

## 处理记录

- 2026-12-17：建档，按用户 Q8 需求描述整理；待确认范围与尺寸约定。
- 2026-12-18：实现并验证。单测新增最小尺寸 / 逻辑像素换算 / 工作区夹紧 / 协议几何往返；`cargo test` 38 passed。debug + release（144 DPI）实测 East/West/North/South/NE/NW/SE/SW 8 个把手均触发 `ipc: Resize(...)` 并上报 `geometry`；最小 360×600 / 360×480 生效，最大夹到工作区 2560×1528；SW 拖动溢出时 `geometry clamped live to (982,472 1255x1056)`（平移回工作区）。快窗失败态在保存几何 360×480 下 `quick rect: 1380,592 540x720`（`docs/shots/004-pre-0007-quick-error-360x480.png`）；最小 / 最大截图 `004-pre-0007-panel-min-360x480.png`、`004-pre-0007-panel-max-2560x1528.png`。完整 `scripts/check.ps1` → `CHECK OK`。状态 fixed，待用户验收后关闭。
