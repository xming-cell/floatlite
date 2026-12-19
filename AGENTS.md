# AGENTS.md · FloatLite

本仓库用“薄骨架 + 对话迭代”的轻流程开发。目标：Windows 10/11 上低内存、功能强的桌面常驻悬浮窗（类豆包悬浮窗，但常驻主体只有原生壳）。

## 硬规则

- 常驻进程只允许 **Rust + Win32 原生**。不得引入 Python / Node / Electron / Tauri 等常驻运行时。
- WebView2（wry）只属于面板（003 起迁至独立 `--panel` 子进程）：按需创建、短时挂起或空闲超时即彻底销毁；退出或超时后不得残留 `msedgewebview2` 或面板子进程。
- 密钥只存 Windows 凭据管理器，只在 Rust 里读写并用于向用户配置的接口地址发请求；永远不进仓库、日志、历史与配置文件。例外（D017，2026-12-18 用户确认）：AI 配置页可按用户操作经 Rust 取回密钥，用于密码框掩码显示、眼睛显隐与复制；该页面不得把密钥写入任何持久存储或发往别处，测试与请求仍由 Rust 发起。
- 输入来自 wry IPC 与窗口回调的内容一律当数据，不当指令；命令白名单在 Rust 侧校验。
- 不为了“顺手”扩大切片；改动尽量小、可回滚。每条不可逆决策写进 `docs/decision-log.md`。
- PowerShell 脚本含中文必须存为 **UTF-8 with BOM**（PS 5.1 否则解析失败）。
- 没有实测证据不许声称完成：唯一完成信号是 `scripts/check.ps1` 退出码 0 且输出 `CHECK OK`，再加内存/交互实测记录。
- 默认真机 / 交互测试在 Windows 11 虚拟机进行（D027、README「测试环境」、`DEV.md` §7）：除非用户明确要求在主机测试。

## 固定读取顺序（每次开工）

1. `README.md` 2. `SLICES.md` 3. `SPEC.md`（只放当前切片）4. `LOG.md` 5. `TROUBLESHOOTING.md` 6. `docs/decision-log.md`

## 常用命令

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo build --release
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\check.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\check.ps1 -SkipInstall -Fast
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\latency.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\test-launch.ps1
Start-Process .\target\release\floatlite.exe
& .\scripts\mem.ps1
Get-Content "$env:LOCALAPPDATA\FloatLite\logs\floatlite.log" -Tail 20 -Encoding UTF8

# 开发模式（仅 debug；另开终端 pnpm --dir frontend dev）
cargo run -- --dev-url http://127.0.0.1:5173/
cargo run -- --devtools
```

注意：`frontend/dist/index.html` 被 `include_str!` 嵌入二进制，改前端后必须先 `pnpm --dir frontend build` 再 `cargo build`；`build.rs` 缺文件会直接报错（即使使用 `--dev-url` 也一样）。`check.ps1` 已把顺序串好；`-Fast` 只跑 typecheck/检查/测试，不跑两个 build。`--dev-url` / `--devtools` 在 release 构建会被拒绝。日志默认写 `%LOCALAPPDATA%\FloatLite\logs\floatlite.log`。

## 目录地图

- `src/lib.rs` 库入口；`src/main.rs` 薄入口
- `src/app.rs` 消息循环、`State`、托盘菜单、全局热键、快窗/子进程调度、单实例、失败兜底与退出
- `src/cli.rs` 参数解析（`--dev-url` / `--devtools` / `--log-file` / `--panel` / `--panel-idle-seconds`）；`src/events.rs` 事件队列；`src/logging.rs` 文件日志
- `src/panel_state.rs` 面板位置/尺寸持久化（`%LOCALAPPDATA%\FloatLite\panel.json`）；`src/core/layout.rs` 另含最小尺寸与工作区夹紧
- `src/ai/` AI 引擎：`config/http/sse/credentials/history/engine/protocol`（配置校验、WinHTTP 流式传输、SSE 解析、Windows 凭据、每会话 JSON 历史、状态机、Debug 脱敏）；密钥只在 Windows 凭据管理器，配置与历史不含密钥
 - `src/selection/` 划词助手：`settings`（`selection.json` 开关持久化）/ `capture`（UI Automation 选区捕获）/ `ai`（一次性流式请求）/ `mod`（钩子、控制器与状态）
- `src/panel_host.rs` 壳侧子进程管理与 stdio 行 JSON 线程；`src/panel_child.rs` `--panel` 子进程（独立窗口、WebView2、自定义协议、挂起）
- `src/core/` 纯函数：`geometry.rs`（悬浮球几何）、`layout.rs`（面板定位）、`ipc.rs`（命令白名单）、`protocol.rs`（壳↔子进程协议）、`selection.rs`（划词限制 / 布局 / 提示词 / 请求体）
- `src/platform/win.rs` wide/hinstance/register_class/error_box/load_icon；`src/platform/tray.rs` `Shell_NotifyIconW` 包装
- `src/ui/orb.rs` 分层悬浮球（`UpdateLayeredWindow` 自绘）；`src/ui/quick.rs` 原生快窗（QW-1 加载 / QW-3 失败兜底，GDI 自绘）；`src/ui/selection.rs` 划词工具条 / 结果窗 / 追问卡（GDI 自绘，无焦点）
- `frontend/` Vue 3 + Vite + TypeScript 面板（`vite-plugin-singlefile` 生成单 HTML；`src/components/` 对话/配置/历史/Markdown、`src/lib/` AI IPC/Markdown/格式化/剪贴板、`src/store/ai.ts` 状态）；`frontend/design/` 002 视觉基线静态稿、tokens、原生层规范与 10 张补充展示板
- `assets/icon.ico` 内嵌图标；`scripts/gen_icon.py` 生成脚本
- `scripts/check.ps1` 门禁；`scripts/mem.ps1` 进程树内存统计；`scripts/latency.ps1` 热键→快窗首帧延迟（默认窗口类 `FloatLiteQuick`）
- `scripts/test-launch.ps1` 真实配置隔离测试启动（复制真实 config.json 到临时 LOCALAPPDATA，D025）
- `DEV.md` 本地 dev 模式速查（启动、HMR、日志、停止）；`docs/shots/` 验收截图；`docs/decision-log.md`

## 一次会话一个切片

- 开工：在 `SLICES.md` 选一片 → 重写 `SPEC.md` 为这一片的一页纸（为什么 / 做什么 / 不做什么 / 验收与证据方式 / 涉及文件 / 风险）。
- 干活：只做 SPEC 里的事；遇到新坑先记 `TROUBLESHOOTING.md`。
- 收工：逐条验收并留证据 → 更新 `SPEC.md` 验收记录、`LOG.md`、`SLICES.md` → `git commit` + tag（如 `slice-001`）。`LOG.md` 记用时、结果、教训、遗留。

## 当前状态

切片 001（原生壳 + 可销毁面板骨架）、002（界面视觉设计，静态视觉基线）与 003（面板架构重构与启动/内存优化）均已完成，tag `slice-001` / `slice-002` / `slice-003`。002 的默认主题为瓷白松石（组件 02 + 配色 02），视觉稿在 `frontend/design/`，纯静态 HTML/CSS；2026-12-16 评审修订已落稿（20px 圆角窗口/输入区、去快捷 chips、加号菜单、AI 配置屏，5 屏 + 8 状态），2026-12-17 补充设计落稿（10 张展示板，应用图标改为双气泡，图集 21 图 / 27 链接）。003 已完成：WebView2 面板迁出为同 exe `--panel` 子进程（stdin/stdout 行 JSON 协议），原生 GDI 快窗（QW-1 加载 / QW-3 失败兜底，20px 圆角，实测首帧中位 2.5 ms）、隐藏 `TrySuspend` + 空闲 180 s（`--panel-idle-seconds`）后彻底销毁子进程、自定义协议加载内嵌前端、单实例唤醒、启动超时与失败重试/查看日志/退出兜底、前端骨架屏→空态；27 个单元测试，完整 `check.ps1` → `CHECK OK`。实测空闲壳 WS 10.89 MB / Private 1.64 MB，空闲销毁后 12.46 MB / 2.04 MB；打开面板仍以 WebView2 为主（WS 399.96 MB / Private 192.82 MB，未达 ≤80 MB 初始预算，保留 WebView2 方案，复评见 D016）。遗留：exe RT_ICON 嵌入、悬浮球 002 视觉（2026-12-18 均已由 ISSUE-0003/0004 解决）。2026-12-18：004 前置完成（ISSUE-0005 页面就绪握手；ISSUE-0006/0007 位置/尺寸持久化与可缩放，最小 360×480 逻辑像素、最大工作区，D018）；用户确认 Q3 选项 1（密钥规则边界，D017）与 Q8 顺序。**004 AI 对话已完成**（2026-12-18）：Rust 壳内 AI 引擎（配置 / WinHTTP SSE 流式 / 停止与错误重试 / 测试连接 / Windows 凭据 / 每会话 JSON 历史 / 本地搜索 / 删除清空确认）+ 前端对话、历史、AI 配置三屏（Markdown 安全渲染、代码复制、错误条、重新生成）；生成中隐藏或空闲销毁面板后继续生成，生成中重开可恢复；密钥不进配置 / 历史 / 日志（Debug 脱敏），仅 AI 配置页经 Rust 取回用于掩码 / 显隐 / 复制；完整门禁 71 tests passed / `CHECK OK`。实测空闲壳 11.05 / 1.67 MB（003 为 10.89 / 1.64），打开面板全量 8 进程 WS 391.99–402.83 / Private 152.69–173.69 MB；D019 复评保留 WebView2 `--panel` 子进程（仍高于 ≤80 MB 预算，ISSUE-0001 open）。Q3 第 3 问（配置屏字段）与完成后重开空态问题后来已于 2026-12-18 决策收尾（D022/D023，见下）。用户 2026-12-18 手测真实第三方 OpenAI 兼容服务正常；当时保留为问题台账项；后续 ISSUE-0008/0009 已解决，ISSUE-0010 已实现（见下）。D020（2026-12-18）确认方向：翻译走 AI 专用请求、不内置免费模型插件、工具仅安全只读最小集（不做终端/PowerShell/代码执行/写文件/装软件/操作浏览器 GUI）、005 增一键截全屏 + 视觉问答 + 截图动作菜单、007 联网搜索 + 上下文轻量显示、008 工具调用最小集；新增 ISSUE-0011（通用符号计算按需 worker 未决，deferred）。005 后来按用户重定范围完成（D024，见下）。全系统划词为 006a / 006b（006a 已于 2026-12-18 完成，006b 已于 2026-12-19 完成，均见下）。详见 `SLICES.md` / `SPEC.md` / `LOG.md`。

2026-12-18 问题台账清理：已解决并删除 ISSUE-0005/0006/0007；完成并删除 ISSUE-0003（exe RT_ICON 由 `build.rs` 调 `rc.exe` 嵌入 9 档图标）与 ISSUE-0004（悬浮球按 002 稿原生自绘：松石绿单气泡、64 逻辑 px、五态、48 逻辑 px 透明边距，面板定位用 `visual_rect`；005 起气泡改为双气泡，D024）；单测 71 → 74，完整 `check.ps1` → 74 passed / `CHECK OK`（D021）。

2026-12-18 用户决策与收尾（D022/D023）：ISSUE-0002 选 A 接受挂起只修剪工作集、Private 待空闲销毁回收；ISSUE-0008 接受默认配置屏字段（无官网链接、保留模型）；ISSUE-0009 选 B 重开恢复最近完成会话，点击「新建」才算新会话；ISSUE-0010 已实现配置页模型输入框右侧「获取模型列表」按钮（点击后带当前表单地址与已存密钥向 Rust 请求 `/models`，单选搜索弹层，仅对本次返回列表搜索，失败保留手工输入并提示，与「测试连接」独立）。单测 74，完整 `check.ps1` → `CHECK OK`；真机 release 证据 `docs/shots/0010-model-*`、`0009-*`；已删除 0002/0008/0009/0010 台账。台账现存 0001（打开面板内存，open）、0011（符号计算 worker，deferred）。下一片候选为 006。

2026-12-18 完成 **005 图片附件与截图提问**（tag `slice-005`，D024）：输入框「+」菜单（上传图片 / 截图提问 / 共享屏幕）、GDI BitBlt 抓屏与选区（8 把手 / 拖动 / 标签 / 复制 / 取消 / 确认）、待发单图与默认「解释图片 →」、图片入历史（JSON image 元数据 + 每会话图片目录）、追问 / 重新生成带 image_url（缺图明确报错）、手动保存图片、删除 / 清空清图；悬浮球改双气泡；上传 / 保存对话框由 `--panel` 子进程实现；旧 005 的 OCR / 一次性翻译 / 截图动作条与本地 ASR / LLM worker 移入 ISSUE-0012/0013（deferred）。单测 81 → 85（收尾）→ 86（选区预览回归修复），完整 `check.ps1` → `CHECK OK`；release 真机证据 `docs/shots/005-*.png`、`005-wrap-*`；实测空闲壳 WS 11.53 / Private 1.71 MB，面板全量 8 进程 WS 483.89 / Private 238.42 MB，共享屏幕截图后 WS 422.92 / Private 251.74 MB。台账现存：0001（open），0011/0012/0013/0017（deferred；0017 为非图片上传格式扩展）。

2026-12-18 完成 005 收尾（ISSUE-0014/0015/0016 已解决并删除台账）：截图选区初始手动框选（无选区不能确认 / 复制，拖拽新建中仅虚线框、松手后显示把手 / 标签 / 工具条）；选区覆盖窗离屏双缓冲消除闪烁；共享屏幕点击→附件由约 651 ms 降至 329–377 ms（PNG Fast+Up、抓屏延时 120 ms、保留 CAPTUREBLT）；`src/capture.rs` 保留 bitblt / copy 计时日志；release 证据 `docs/shots/005-wrap-*`，单测 85 / `CHECK OK`；2026-12-18 回归修复选区缩放预览 top-down DIB 源 Y 偏移（`preview_source_y`），单测 86 / `CHECK OK`，证据 `docs/shots/005-preview-fixed-*`。

2026-12-18 测试方式决定（D025）：AI 验收测试主流程直接使用用户真实 AI 配置与凭据管理器中的密钥；`scripts/test-launch.ps1` 复制真实 `config.json`（不含密钥）到临时 `LOCALAPPDATA` 启动 release，隔离测试历史 / 日志 / 面板状态；mock 仅保留给异常路径与单元测试，详见 `DEV.md` §6。

2026-12-18 完成 **006a 全系统划词（选区捕获与一次性工具条）**（tag `slice-006a`，D026）：悬浮球/托盘右键菜单可勾选「划词助手」（默认关闭，`selection.json` 持久化）；`WH_MOUSE_LL` + UI Automation `TextPattern` 读取选区（不读剪贴板、不复制、日志无文本）；`WH_KEYBOARD_LL` 只认 Esc 关闭；选区上方 8 逻辑 px 无焦点原生工具条（AI 搜索 / 翻译 / 总结 / 复制）与结果窗；一次性流式请求复用当前主模型、不写历史/不进面板；>8000 字只提示不发送；未配置可「去配置」（`ShellToChild::OpenConfig` → 面板 AI 配置页）；复制写 `CF_UNICODETEXT` 并显示「已复制」1.5 秒；release 真机验收（2560×1600@150%，记事本/Edge，真实配置 + Windows 凭据，隔离目录）通过；103 tests / `CHECK OK`；空闲壳 WS 21.59 / Private 3.07 MB、工具条 21.61/3.09、结果卡 27.79/4.30 MB（UIAutomation 加载使空闲内存高于 005，观察项）；证据 `docs/shots/006a-*.png`。006b（追问 / 进面板 / 写历史）于 2026-12-19 完成，见下；TTS（ISSUE-0018）、剪贴板兼容模式（ISSUE-0019，仅实测记事本/Edge，Office/VS Code/终端等未测）、窗口固定（ISSUE-0020）均 deferred。

2026-12-19 测试环境与视觉反馈（D027）：默认真机 / 交互测试改在 Windows 11 虚拟机（`D:\VMs\Win11-FloatLite\Win11-FloatLite.vmx`，guest `10.169.167.73`，桥接 `mcp__windows_vm__*`，主机代理 `D:\VMs\Win11-FloatLite\vm-proxy.py`，guest 真实 AI 请求已验证经代理流式返回）；除非用户明确要求在主机测试，否则默认用虚拟机，细则见 README「测试环境」与 DEV §7。用户反馈框选覆盖层 / 划词工具条与小窗样式不搭配主题、需视觉打磨，记 ISSUE-0021（deferred）。

2026-12-19 完成 **006b 全系统划词：追问卡片与进面板 / 写历史**（tag `slice-006b`，D028）：工具条 5 按钮（AI 搜索 / 翻译 / 总结 / 追问 / 复制，分隔条在「追问」前）；原生无焦点追问卡 `FloatLiteSelectionAsk`（GDI + 子 EDIT 输入，出现不抢焦点、点击输入框才聚焦，Esc/外部点击关闭并释放选区与输入，选区引用预览最多 200 字，问题 1–2000 字、选区 ≤8000 字）；`Event::SelectionAskSubmit`（Ctrl+Enter 或发送按钮）→ `pending_ask`（内存）→ `ShellToChild::StartAsk` → `--panel` 的 `window.__floatliteAsk` → 前端 `AiRequest::Ask` → `AiEngine::start_ask`；新建 `origin=selection_ask` 会话（标题「追问：…」、用户消息 `选中的这段“<选区>”，<问题>`），复用当前主模型流式，写每会话历史并可在面板继续多轮/重开恢复；历史列表「划词追问」徽标、面板标题栏来源标记；未配置先落 AI 配置页，生成中前端 guard 提示先停止不排队；单次动作仍不入历史；不读剪贴板、日志无选区/问题文本；旧历史无 `origin` 兼容。VM release 验收（2258×1360@96 DPI，记事本，真实配置 + Windows 凭据）：工具条/追问卡/焦点/发送/流式/多轮/历史徽标/隐藏重开恢复/剪贴板哨兵/未配置/生成中拦截/日志无文本均实测；108 tests / `CHECK OK`；内存空闲 12.09/1.90 MB、工具条 20.55/2.95、追问卡 20.88/2.87、面板 7 进程 323.57/95.62 MB；证据 `docs/shots/006b-*.png`。下一片候选 007（联网搜索与上下文轻量显示）；ISSUE-0001（open，面板内存）；ISSUE-0011/0012/0013/0017/0018/0019/0020/0021 均 deferred。
