# 0003 · exe 文件图标（RT_ICON）尚未嵌入

- 状态：open
- 来源：003 遗留（用户 2026-12-17 复述）
- 关联切片：待定
- 严重度：低

## 现象

`target/release/floatlite.exe` 自身没有嵌入 RT_ICON 资源，资源管理器 / 文件属性 / 任务栏看到的 exe 图标不是双气泡图标；运行时窗口与托盘图标则通过 `LoadIcon` 读取 `assets/icon.ico`，可以显示新图标。

## 证据 / 线索

- `assets/icon.ico` 已由 D013 / D014 生成 9 档双气泡图标（16–256）。
- `build.rs` 目前只检查 `frontend/dist/index.html`，没有 Windows 资源编译步骤；环境缺少 `rc.exe`（D014 记录）。
- 详见 D013 / D014。

## 期望

- 构建产物 exe 内嵌 `assets/icon.ico` 的 RT_ICON / RT_GROUP_ICON，资源管理器、文件属性、任务栏一致显示双气泡图标。
- 构建链可复现（不依赖本机手工操作），`scripts/check.ps1` 仍能通过。

## 当前处理

- 未开始。

## 验收 / 关闭条件

- 资源查看工具或 PowerShell 读回 exe 图标资源，与 `assets/icon.ico` 的双气泡档位一致；截图资源管理器 / 任务栏显示；完整门禁通过。

## 处理记录

- 2026-12-17：建档。
