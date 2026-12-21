# 0022 · 006c 划词工具条视觉仍不自然（文字彩边、图标锯齿、箭头接缝）

- 状态：open（修复完成，待用户确认）
- 来源：用户反馈 2026-12-21（m02864，图1 工具条截图）
- 关联切片：006c（工具条 / 结果卡 v2）；相关 `ISSUE-0021`
- 严重度：中（不影响功能，但 006c 视觉尚未获用户认可）

## 现象

用户反馈 006c 划词工具条样式仍然看起来不自然，无法具体指出（截图 `docs/shots/006c-feedback-toolbar.png`）。放大 4 倍（`docs/shots/006c-feedback-toolbar-x4.png`）可见：

- 文字边缘有橙/蓝彩色 fringe，整体发虚、偏粗重；与设计稿轻量字重不一致。
- 16px 图标笔画粗细不均、局部粘连/断裂：翻译图标（“文A”）、AI 搜索（放大镜+星）、总结（三横线）、复制（双方框）在放大后明显锯齿；结果卡右上「复制 / 重转 / 关闭」图标同样锯齿（`docs/shots/006c-feedback-header.png`、`006c-feedback-header-x4.png`）。
- 工具条底部箭头与胶囊接合处有横向灰线/重边，像悬空的小三角，不像设计稿的圆角旋转方块与边框一体。
- 同一渲染方式还覆盖结果卡正文与 header 图标；因此不只工具条，结果卡文字观感也可能受影响（待用户复测确认）。

## 复现 / 证据

- 环境：用户主机，006c release（tag `slice-006c`）；用户未提供 DPI / 系统缩放 / Windows 版本。
- 步骤：在外部应用选中文字 → 出现划词工具条 / 生成结果卡。
- 实际：如上，用户主观评价“还是看起来不自然”。
- 期望：与 `frontend/design/screens/selection-v2.html` 设计稿观感一致（轻量清晰文字、平滑均匀图标、箭头与胶囊一体）；由用户确认新截图。

代码对照（排查线索，待实测确认，不等于定论）：

- 字体渲染：`src/ui/selection.rs:1449` 使用 `CLEARTYPE_QUALITY` 把文字画进 32bpp DIB，随后 `present` 用 `UpdateLayeredWindow` 逐像素合成 alpha（`src/ui/selection.rs:1855-1928`）；ClearType 子像素在分层窗口下可能保留彩色 fringe，灰阶抗锯齿（`ANTIALIASED_QUALITY`）可能是更稳的选择。
- 字体/字重/字族：`src/ui/selection.rs:183` `FontId::Tool => (12.0, 600, Face::Ui)`，设计稿 `frontend/design/screens/selection-v2.html:26` 为 `font: 500 12px` 且 `frontend/design/tokens.css:64` 首选 `"Segoe UI Variable Text", "Segoe UI", "Microsoft YaHei UI"`；实现只建 `Microsoft YaHei UI`（`src/ui/selection.rs:1425`），拉丁字符与中文字重/间距与设计稿不同。
- 图标/描边：`src/ui/selection.rs:1543,1601,1615,1630` 全部用 `CreatePen(PS_SOLID, ((width * self.s).round() as i32).max(1), color)`，96 DPI 下为 1px 非抗锯齿线且无圆头/圆角连接；设计稿 SVG 为 24 视图、`stroke-width:1.7`、`stroke-linecap/linejoin: round`（`frontend/design/screens/selection-v2.html` 内 SVG）。`src/ui/selection.rs:1696-1800` 图标用 GDI 折线近似，复制图标前后框（1722-1743）在 16px 下粘连。
- 箭头：`src/ui/selection.rs:1972-1988` 在圆角矩形（1963）之后画白色三角 `fill_polygon` + 开放 `polyline`；胶囊底边与三角形基座之间存在 0.5px 偏移（`body_h - 0.5`），可能露出残留边框。设计稿 `frontend/design/screens/selection-v2.html:25` 用 9×9 旋转方块 + 2px 圆角与胶囊边框接合；实现箭头为 16×8 尖三角（`src/core/selection.rs:15` `TOOLBAR_CARET_HEIGHT: i32 = 8`）。
- 固定按钮宽度 `src/core/selection.rs:20` `TOOLBAR_BUTTON_WIDTHS: [i32; 4] = [82, 66, 66, 66]`，与设计稿按内容 + 10px padding 的排布不同，可能带来字间距/留白不匀。

## 当前处理

仅建档，未改任何产品代码（用户 2026-12-21 要求先记录、自己复测后再定）。未连接 VM 复拍：2026-12-21 15:05 连接 `10.169.167.73:8000` 超时；当前证据为用户截图 + 放大核对 + 代码对照。建议与 `ISSUE-0021` 合并评估，或按用户要求单开视觉修复。

## 验收 / 关闭条件

- 用户确认工具条（含箭头、图标、文字）与结果卡 header 的新视觉自然，与设计稿一致；
- 替换后证据截图（工具条 / 结果卡 / header）写入 `docs/shots/`；
- 保留 006c 已验收的尺寸、命中区、无焦点、不读剪贴板行为；
- 完整 `scripts/check.ps1` 退出 0 且输出 `CHECK OK`。

## 处理记录

## 修复与实机验证（2026-12-21，VM release，2258×1360@96 DPI）

### 定位
- GDI 探针实测：`lfHeight=-13` 时 `Segoe UI Variable Text` 的 CJK 链接宽度 112 px/7 字（16 px/字），比设计 13 px 大 1.23×，导致 `estimate_width`（13 px/全角）折行后正文超出右边界被裁切，观感也偏大偏重；`Microsoft YaHei UI` 为 91 px/7 字（13 px/字）符合预期。
- ClearType 彩边来自 `CLEARTYPE_QUALITY` 写入 32bpp DIB 后经 `UpdateLayeredWindow` 逐像素 alpha 合成；图标 1px GDI 折线无抗锯齿；箭头为 16×8 白三角 + 开放折线，与胶囊底边有 0.5 px 偏移/灰线。

### 修复
- 字体：`ui_face_name()` 顺序改为 `Microsoft YaHei UI` → `Segoe UI` → `Segoe UI Variable Text`（注释说明 GDI 字体链接放大中文 1.23× 并破坏折行）；`FontSet::new` 与 `create_edit_font` 改用 `ANTIALIASED_QUALITY` 灰阶抗锯齿；`font_spec` 对齐设计稿字重：Tool 12/500、Toast 11.5/500、Chip 10.5/500、Button 12/500（Title 13/600、Kicker 10.5/600、Body 13/400 不变）。
- 图标：全部按 `selection-v2.html` 的 SVG 几何重写（24 视图、stroke 1.7 缩放、round cap/join、圆形/圆角框/贝塞尔采样），改用 SDF 软件灰阶 AA 绘制。
- 工具条 caret：改为 9×9 旋转 45° 方块与胶囊边框一体（白色填充盖底边 + 只描左下/右下边框），阴影 mask 同步改为胶囊 ∪ 旋转方块。
- 软件 AA：`Draw` 的圆角/边框/圆/线/折线改为逐像素 SDF coverage src-over 混合（`paint` / `round` / `round_border` / `stroke`），去掉 GDI 图元绘制；文本仍走 GDI 写同一 DIB。

### 实机结果
- 修复后截图：`docs/shots/006c-0022-toolbar-fixed.png`（工具条 3× 裁切：灰阶 AA、图标平滑、caret 与胶囊融合）、`docs/shots/006c-0022-result-fixed.png`（结果卡 1.5×）、`docs/shots/006c-0022-header-fixed.png`（header 2.2×）。
- 结果卡正文不再裁切（首行右缘留白正常）；工具条窗口 (308,173)-(656,311) 宽 348、结果卡窗口 (232,295)-(732,805)、edit (300,692)-(634,714)，hit 区与布局尺寸不变。
- 回归：完整 `scripts/check.ps1 -SkipInstall` 退出 0，134 tests passed，`CHECK OK`；ISSUE-0023 性能复测通过（见 `0023` 文档）；无残留面板进程。
- 待用户复测确认视觉自然度；确认后删除本 issue。

## 处理记录

- 2026-12-21：按用户反馈建档（m02864 第 1 点）；未改代码，等待用户复测 / 补充系统 DPI 信息。
- 2026-12-21：定位 ClearType/字体链接/图标/箭头问题；完成灰阶 AA、字体族与字重、SDF 图标、caret 一体、正文折行修复；VM release 实机截图通过，等待用户确认。

