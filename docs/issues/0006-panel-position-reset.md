# 0006 · 面板移动后关闭再打开回到默认位置

- 状态：fixed
- 来源：用户报告（2026-12-17 23:39，Q8）
- 关联切片：004 前置（已完成，待用户验收）
- 严重度：中

## 现象

打开面板并拖动到新位置后关闭，再次打开时面板出现在由悬浮球重新计算的默认位置，而不是上次移动后的位置。

## 复现 / 证据

- 环境同 ISSUE-0005（debug + dev-url，2560×1600@144DPI）。
- 步骤：打开面板 → 拖动 → 关闭 → 再打开。
- 日志证据（2026-12-17，UTC）：
  - `15:36:44.211Z ipc: Drag`，`15:36:46.114Z panel: closed (toggle)`，`15:36:46.388Z panel: open begin rect=(1780,592 630x900) dpi=144`。
  - `15:37:09.823Z ipc: Drag`，`15:37:13.690Z panel: closed (toggle)`，`15:37:13.938Z panel: open begin rect=(1780,592 630x900) dpi=144`。
  每次打开的 rect 相同。
- 代码：`src/panel_child.rs:508-513` 的 `Command::Drag` 用 `ReleaseCapture` + `WM_NCLBUTTONDOWN(HTCAPTION)` 移动面板子进程窗口；壳侧 `src/app.rs:323-376` 的 `open_panel` 每次调用 `panel_rect()`（`src/app.rs:383` 起）按悬浮球位置重新计算位置与 `layout::panel_size(dpi)`，没有保存上次窗口位置。
- 期望：关闭/重开后恢复上次移动后的位置；重启应用也保留；换分辨率或显示器后若越界则夹回可见工作区，不丢到屏幕外。

## 当前处理

已修复（2026-12-18，D018）。面板子进程在 `WM_EXITSIZEMOVE` 时上报 `geometry{rect,dpi}`（`ChildToShell::Geometry`）；壳侧换算为逻辑位置 / 尺寸并原子写入 `%LOCALAPPDATA%\FloatLite\panel.json`（失败回退 `%TEMP%`），启动时加载，打开面板时优先使用保存几何并按当前工作区夹紧；仅在无保存几何时退回原悬浮球默认定位。首帧快窗与失败态使用同一 rect。

## 验收 / 关闭条件

- 移动 → 关闭 → 重开，位置与关闭前一致；重启应用后仍保留。
- 窗口不会被恢复到工作区之外；首次使用的默认定位仍符合现有布局。
- `scripts/check.ps1` 通过；记录截图/窗口坐标；状态 `fixed`，待用户验收后 `closed`。

## 处理记录

- 2026-12-17：建档，用户报告 + 日志证据。
- 2026-12-18：修复并验证。debug：拖动标题栏后 `panel.json` 更新，关闭重开恢复；保存几何超出工作区时日志 `saved geometry clamped to work area` 并平移回可见区。release：移动后关闭重开 `open begin rect=(1380,592 540x900)`，杀进程重启后仍 `open begin rect=(1380,592 540x900)`（`docs/shots/004-pre-0006-release-restart-geometry.png`）；`panel.json` = `{"height_logical":600,"left":1380,"top":592,"version":1,"width_logical":360}`。完整 `scripts/check.ps1` → 38 tests passed / `CHECK OK`。状态 fixed，待用户验收后关闭。
