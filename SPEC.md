# SPEC · 003 面板架构重构与启动/内存优化

## 一句话目标
把 WebView2 面板迁出常驻壳：同 exe 的 `--panel` 子进程承载面板，热键/点击先显示原生快窗（QW-1/QW-3），再异步接续 WebView2；关闭后短时挂起保活，空闲超时彻底销毁子进程；补齐单实例、启动超时与失败兜底。

## 为什么现在做
- 001 实测：热键→面板可见 1.3–2.0 s（中位 1183.7 ms，目标 ≤150 ms）；关闭后常驻壳 PrivateBytes 仍约 36 MB；打开面板时私有工作集约 114 MB、WorkingSet 388–408 MB。
- 002 已定下瓷白松石视觉与 003 快窗规范（QW-1 加载 / QW-2 接续 / QW-3 失败兜底）；003 首次按稿落地快窗与空态界面。
- 004 AI 对话需要常驻壳保持轻量，面板可独立销毁/重建；面板子进程也为崩溃隔离和后续裁剪 WebView2 参数留出边界。

## 做什么
1. **同 exe 双角色**：`--panel` 子进程。壳与子进程通过 stdin/stdout 行 JSON 交互（壳→子：`prepare{rect,dpi}` / `show` / `hide` / `quit`；子→壳：`ready` / `shown` / `close_requested` / `failed{message}`），`src/core/protocol.rs` 纯函数编解码 + 单元测试；子进程 `CREATE_NO_WINDOW`，stdout 读线程推事件到主线程队列。
2. **壳不承载 WebView2**：壳只保留原生快窗、悬浮球、托盘、热键；启动时 `ImmDisableIME` 避免第三方输入法注入常驻壳；单实例互斥体 `Local\FloatLite.Shell`，第二实例唤醒已有实例打开面板后退出（`WM_APP_OPEN`）。
3. **原生快窗**（`FloatLiteQuick`，新增 `src/ui/quick.rs`）：按 002 的 QW-1/QW-3 用 Win32 GDI 自绘（20px 圆角 `SetWindowRgn`、按 DPI 缩放、细描边、瓷白松石 token 映射）；加载态包含 spinner、标题、快捷键提示；失败态包含“面板内容未能加载”提示、重试 / 查看日志 / 退出 FloatLite 按钮，所有操作不依赖 WebView。
4. **面板子进程**（`src/panel_child.rs`，取代旧 `src/ui/panel.rs`）：独立窗口（圆角 region）；wry + WebView2；内嵌前端改用自定义协议 `floatlite://localhost/index.html`（替代 `with_html`）；裁剪浏览器参数（关闭后台联网/更新/扩展/sync/崩溃上报等）；隐藏时 `TrySuspend` + `EmptyWorkingSet` 修剪工作集；关闭空闲超时后退出。
5. **生命周期**：打开 → 快窗立即显示 + 拉起子进程并 `prepare` → 子进程 `ready`/`shown` 后收起快窗；热键/关闭 → 子进程隐藏并挂起 → 默认空闲 180 s（`--panel-idle-seconds`，0..=3600）销毁子进程，壳存活；超时前重开复用现有子进程，之后重新拉起。子进程失败/退出 → 壳清理并在快窗显示错误态（可重试、查看日志、退出）；启动超过 10 s 未 ready 也按失败处理（启动超时）。
6. **前端按稿**：`frontend/src/App.vue` 重写为骨架屏（QW-2）→ 就绪空态（empty.html 视觉，标题栏/新会话输入区/状态栏），`main.ts` 引入 `design/kit.css`；移除旧的 Draft 协议与 `__floatliteDraft`；`__floatliteShown` 后至少保留 180 ms 骨架屏再切就绪；保留标题栏拖动、关闭、Esc、输入聚焦。
7. **脚本与测试**：`latency.ps1` 默认窗口类改为 `FloatLiteQuick`（测快窗首帧）；`--panel-idle-seconds` 解析、协议编解码等单元测试（18 → 27 个）；无残留子进程；失败兜底与单实例实测。

## 不做什么
- 不接 AI 对话 / SSE / 历史持久化 / 设置（004）；不接截图 / OCR / ASR / LLM worker（005）；不做全系统划词（006）。
- 不重画悬浮球（仍为 001 的蓝色三点）；不改托盘菜单项；不做主题切换、热键录制、首次引导。
- 不向 exe 嵌入 RT_ICON 资源（环境无 rc.exe，仍遗留）；不改桌面/开始菜单快捷方式。
- 不把面板改成纯 Rust 原生聊天 UI；本片继续用 WebView2 作为面板渲染器。
- 不改变 420×600 逻辑尺寸、悬浮球定位/工作区夹紧规则；不新增外部字体、图片、CDN 或 UI 组件库。

## 验收与证据
| # | 验收项 | 预期 | 结果 | 证据 |
|---|--------|------|------|------|
| 1 | 壳不承载 WebView2 | 空闲壳 1 进程、`webview2=0`；关闭/销毁后无残留 | ✅ | `mem.ps1`：空闲壳 WS 10.89 MB / Private 1.64 MB；打开面板时 `mem.ps1` 显示壳 + 子进程 + 6 个 msedgewebview2；空闲超时销毁后仅剩壳 WS 12.46 MB / Private 2.04 MB、`webview2=0`。 |
| 2 | 快窗首帧延迟 | 热键→快窗可见 ≤150 ms | ✅ | `latency.ps1 -Direct -Iterations 9 -Json`：首帧 30.1 ms、中位 2.5 ms、p90 30.1 ms、pass=true；热键模式 5 次：首帧 23.1 ms、中位 12.6 ms、p90 23.1 ms、pass=true。 |
| 3 | 冷打开接续 | 快窗立即可见，WebView2 随后接续，骨架屏可见 | ✅ | 冷打开日志：child spawned → child initialized 372 ms → prepare → page load → webview ready 426 ms → child ready → shown 16 ms，全程约 0.45 s；截图 `docs/shots/003-quick.png`（QW-1）、`003-panel.png`（空态）、`003-panel-hot.png`（热重开）。 |
| 4 | 挂起与空闲销毁 | 隐藏后挂起；空闲超时杀子进程与全部 msedgewebview2，壳存活 | ✅ | `--panel-idle-seconds 2` 实测：隐藏后 1 s 仍有 7 进程（壳 WS 1.43 MB）；约 3.5 s 后仅 1 个 floatlite 进程、`webview2=0`；日志 `panel: suspended (generation 2)` → `panel: destroying child pid=22800 (idle timeout)` → `panel: quit requested` → `panel: exiting`。 |
| 5 | 失败兜底 | WebView2 初始化失败时壳不崩、显示 QW-3、可重试/查看日志/退出 | ✅ | 设 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` 指向不存在目录：日志 `ERROR panel: fatal: 创建 WebView2 失败：… HRESULT(0x80070002)`、`panel: child failed`、`panel: aborting child pid=… (child failed)`；截图 `docs/shots/003-error.png`；无子进程残留。真实鼠标点击“重试”→ `panel: retry requested` → 再次 spawn → 再次失败；点击“退出 FloatLite”→ 壳退出码 0、日志 `shell: shutdown complete`。 |
| 6 | 单实例 | 第二实例唤醒已有实例后退出 | ✅ | 第二实例日志 `shell: existing instance detected, wake_sent=true` 并退出（exit 0）；原壳收 `shell: wake requested by another instance` 后打开面板。 |
| 7 | 界面视觉按稿 | 快窗/空态/失败态与 002 视觉基线一致 | ✅ | `docs/shots/003-quick.png`、`003-panel.png`、`003-panel-hot.png`、`003-error.png` 已目视核对（630×900@144DPI）。 |
| 8 | 门禁 | 完整 `scripts/check.ps1` 退出 0 且输出 `CHECK OK` | ✅ | 2026-12-17 最终运行：27 tests passed、fmt/clippy 通过、前端 dist 110.59 kB / gzip 36.07 kB、release 构建 8.14 s → 退出码 0、`CHECK OK`。 |

### 内存实测（2026-12-17，2560×1600@144DPI，release）
- 空闲壳：1 进程、WS 10.89 MB、Private 1.64 MB、`webview2=0`。
- 打开面板：7 进程（壳 + 子进程 + 6 个 msedgewebview2）、WS 399.96 MB、Private 192.82 MB（面板子进程 WS 20.99 MB / Private 3.2 MB）。
- 关闭挂起后：WS 334.77 MB、Private 190.67 MB（挂起只修剪工作集，Private 不回落）；热重开：WS 376.3 MB、Private 202.82 MB。
- 空闲超时销毁后：1 进程、WS 12.46 MB、Private 2.04 MB、`webview2=0`（壳存活）。

**结论**：启动延迟与常驻/空闲内存目标达成；面板打开期间的内存仍以 WebView2/msedgewebview2 为主，未达到 ≤80 MB 的初始预算。003 保留 WebView2 面板子进程方案（空闲超时即彻底销毁），不在本片切纯 Rust 原生 UI；复评触发点见 D016 与 `SLICES.md` 004。

## 涉及文件
- 新增：`src/panel_host.rs`（子进程管理与 stdio 线程）、`src/panel_child.rs`（`--panel` 进程：窗口、WebView2、协议、挂起）、`src/core/protocol.rs`（协议编解码）、`src/ui/quick.rs`（原生快窗）、`docs/shots/003-{quick,panel,panel-hot,error}.png`。
- 删除：`src/ui/panel.rs`（旧壳内 WebView2 面板）。
- 更新：`src/app.rs`（快窗/子进程调度、失败兜底、重试/退出/查看日志/启动超时、单实例、IME）、`src/cli.rs`（`--panel`、`--panel-idle-seconds`）、`src/events.rs`、`src/lib.rs`、`src/ui/mod.rs`、`src/core/{mod,layout}.rs`、`src/platform/win.rs`、`frontend/src/{App.vue,main.ts,env.d.ts}`、`scripts/latency.ps1`、`Cargo.toml` / `Cargo.lock`、`docs/shots/`、根文档 `README.md` / `AGENTS.md` / `SLICES.md` / `SPEC.md` / `LOG.md` / `TROUBLESHOOTING.md` / `DEV.md`、`docs/decision-log.md`（D016）。

## 风险 / 遗留
1. 面板打开期间 WebView2 内存仍高（私有 ~192.8 MB、WS ~400 MB）；如果 004 对话/长文档体验仍无法接受，再评估纯 Rust 原生 UI 或其他渲染方案。
2. `--dev-url` / `--devtools` 仍仅 debug 支持；dev 模式最终在面板子进程中生效，需继续通过 `cargo run -- --dev-url ...` 验证。
3. exe 文件图标（RT_ICON）与悬浮球视觉尚未按 002 更新；快捷方式未创建。
4. 挂起只修剪工作集，Private 内存不回落；依赖 180 s 空闲超时销毁子进程回收。
5. 依赖系统 WebView2 Runtime；初始化失败时走快窗失败兜底，但功能不可用。
6. 子进程日志与壳共用同一日志文件，日志中 `panel:` / `shell:` 前缀区分来源。
