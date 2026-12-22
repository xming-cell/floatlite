# 0001 · 打开面板时内存仍以 WebView2 为主

- 状态：open
- 来源：003 遗留（用户 2026-12-17 复述）
- 关联切片：004 完成后按 D016 复评
- 严重度：中

## 现象

打开面板后内存主要来自 WebView2（`msedgewebview2` 进程树），超过原定 ≤80 MB 初始预算；常驻壳自身仍保持很小。

## 证据

2026-12-17，2560×1600@144DPI，release，`scripts/mem.ps1`：

- 空闲壳：1 进程，WS 10.89 MB / Private 1.64 MB，`webview2=0`。
- 打开面板：7 进程（壳 + `--panel` 子进程 + 6 个 `msedgewebview2`），WS 399.96 MB / Private 192.82 MB；面板子进程自身 WS 20.99 MB / Private 3.2 MB。
- 隐藏挂起后：WS 334.77 MB / Private 190.67 MB；空闲 180 s 销毁后：WS 12.46 MB / Private 2.04 MB，`webview2=0`。
- 另见 003 的 `LOG.md` / `SPEC.md` 验收记录与 D016。

## 当前处理

- 保留 WebView2 `--panel` 子进程方案；隐藏时 `TrySuspend` + `EmptyWorkingSet`，默认空闲 180 s 彻底销毁子进程（D016）。
- 003 不切纯 Rust 原生 UI；本问题留到 004 对话/长文档落地后复评。
- 2026-12-18（004 后复评，D019）：继续保留 WebView2 `--panel` 子进程；004 需要 Markdown / 富文本 / 流式渲染，暂不切纯 Rust UI。实测打开面板全量 8 进程（壳 + panel + 6 个 msedgewebview2）WS 391.99–402.83 MB / Private 152.69–173.69 MB；仍高于 ≤80 MB 预算，状态保持 `open`。

## 验收 / 关闭条件

- 004 完成后按 D016 复评“对话/长文档体验”与打开面板时的内存。
- 若仍不可接受：给出渲染层替代方案（纯 Rust 原生 UI、进一步裁剪 WebView2 参数等），单独立项并实测通过后再关闭。

## 处理记录

- 2026-12-17：建档；等待 004 后复评。
- 2026-12-18：004 后复评（D019）；确认保留 WebView2 方案，内存仍以 WebView2 为主，问题保持 `open`。
- 2026-12-22：10 片复审（D031）再次确认保留 WebView2 `--panel` 子进程方案，状态仍为 `open`。本轮无新证据推翻 D019；新增记录：007a 未单独测内存；面板冷启动实测 7.7–19 s（`STARTUP_TIMEOUT` 已放宽至 30 s，D030）成为本架构最脆弱项。按 D031 约定，若用户提出 ≤80 MB 硬指标，需重开渲染层评估（纯 Rust GPU UI 或进一步裁剪 WebView2 参数）。
