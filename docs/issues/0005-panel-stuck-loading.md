# 0005 · 面板打开后停在「加载中」骨架屏

- 状态：open
- 来源：用户报告（2026-12-17 23:39）
- 关联切片：待定（阻塞 004 验收）
- 严重度：高

## 现象

用户反馈点击悬浮球后「面板根本打不开了」。实测（debug + `--dev-url`）面板窗口其实出现了，但界面一直停在骨架屏（「加载中 / 内容载入中」），不会进入可用的空态。

## 复现 / 证据

- 环境：2026-12-17 23:40（本地），Windows 2560×1600@144DPI，debug `target/debug/floatlite.exe`（PID 14396，23:04:10 启动，`--dev-url http://127.0.0.1:5173/`），panel 子进程 14944。
- 步骤：点击悬浮球一次。
- 实际结果：`FloatLitePanel` 窗口在 (1780,592) 630×900 可见，但页面停在「加载中」；枚举窗口只有 `FloatLitePanel` 可见，`FloatLiteQuick` 已隐藏，说明不是快窗未隐藏。
- 日志顺序（UTC）：
  - `15:40:54.550Z panel: open begin rect=(1780,592 630x900) dpi=144`
  - `15:40:54.701Z panel: shown in 142 ms`
  - `15:40:54.708Z panel: shown`
  - `15:40:54.752Z panel: page load started http://127.0.0.1:5173/`
  - `15:40:54.807Z panel: page load finished http://127.0.0.1:5173/`
- 代码线索（尚未最终定论）：`frontend/src/App.vue:4` 初始 `loading = true`，只由 `window.__floatliteShown()`（`frontend/src/App.vue:60`）触发 `markShown()` 置为 false；`src/panel_child.rs:410-440` 的 `do_show` 在显示后调用一次 `evaluate_script("window.__floatliteShown && window.__floatliteShown()")`，而日志显示该调用发生在当次页面开始加载之前。若页面晚于回调加载，回调丢失，`loading` 永远为 true。
- 期望结果：每次打开（含空闲销毁后重建、隐藏后重开）都能退出骨架屏进入可用空态；页面加载晚于 show 时也能补发显示通知。

## 当前处理

未开始；待用户确认是否在 004 前先修。初步方向（未实施）：把「已显示」通知做成幂等/可重试，或在页面加载完成且面板可见时主动通知前端；不能只依赖一次可能早于页面就绪的 evaluate_script。

## 验收 / 关闭条件

- debug（dev-url）与 release 各连续打开/关闭 10 次（含空闲销毁后重建），均不再停留骨架屏。
- `scripts/check.ps1` 退出 0 且输出 `CHECK OK`；面板正常进入空态。
- 更新本文件状态与处理记录。

## 处理记录

- 2026-12-17：建档；本地复现并记录日志与窗口证据。
