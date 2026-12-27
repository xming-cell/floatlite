# TROUBLESHOOTING

> 每踩一个新坑，在这里记一条：现象 → 原因 → 修复 → 如何避免回退。

## read_page 在只有系统代理、没有本地 DNS 的机器上报 dns

- 现象（Win11 测试 VM）：`read_page` 日志 `search: 网页读取失败 kind=Network reason=dns total=0`，但同一 guest 里 `Invoke-WebRequest` 与 `web_search` 都能经代理访问网络；`[System.Net.Dns]::GetHostAddresses('sqlite.org')` 失败，`nslookup` 对 8.8.8.8 与网关 `169.254.156.119` 都超时。
- 原因：`read_page` 先用本地 `ToSocketAddrs` 解析并拦截私网 IP；WinHTTP 会自动走系统代理并在代理端解析主机，所以在“只有代理、没有本地 DNS”的 VM 上预校验先于抓取失败。
- 修复：`src/ai/web_page.rs` 的 `resolve_host` 在系统 DNS 失败/为空时改走 `https://223.5.5.5/resolve` 的 JSON DoH（先 A 后 AAAA，4 s 上限、共享调用方 deadline、32 KB 响应上限），解析结果仍交给 `check_public_ip`；私网/本机字面量、重定向与协议校验不变。
- 已知边界：仅有代理的环境无法在这里复核代理解析出的真实目标 IP（已在代码注释注明）。
- 避免回退：不要为了在 VM 里跑通而删掉 `read_page` 的预解析/私网校验；排障时同时验证 `Invoke-WebRequest` 与本地 `GetHostAddresses`，区分“网络不通”和“只有本地 DNS 不通”。

## 划词结果卡追问输入框只能英文（壳线程 IME 被禁用）

- 现象：划词翻译/总结完成后，结果卡底部「继续追问…」原生 EDIT 框只能输入 ASCII，中文输入法无法合成/上屏；粘贴中文与面板输入框正常。
- 原因：`src/app.rs` 在壳主线程调用了 `ImmDisableIME(0)`（003/D016 的内存取舍，当时壳不承载聊天输入）；006c 起追问 EDIT 由同一线程创建，继承线程级 IME 禁用，`ImmGetContext` 无可用上下文。
- 修复（016 / D039）：移除壳启动时的 `ImmDisableIME(0)`，面板子进程不受影响；VM release 用微软拼音实测候选/空格上屏、合成中 Enter 不提交、上屏后 Enter 进面板。
- 避免回退：不要再为「壳不加载输入法」在壳主线程调用 `ImmDisableIME`；若要同时守住壳不加载 IME，需把追问输入隔离到按需子进程（仅换线程仍会把输入法加载进壳进程）。测试原生 EDIT 的中文输入必须走真实输入法（直接塞 Unicode/粘贴不覆盖 IME 合成路径）。

## 划词助手在 FloatLite 面板里点历史/按钮时自动弹出

- 现象：启用划词助手后，在面板点历史入口或历史对话，`FloatLiteSelectionToolbar2` 自动出现；日志 `selection: captured chars=1~2`（不记文本）。
- 原因：全局 WH_MOUSE_LL 对每次 LeftUp 调度 capture；`selection/capture.rs::capture_at` 除 ElementFromPoint 外还把覆盖点击点的 FocusedElement 当候选——WebView2 的 Document 覆盖整个面板，其残留的 UIA TextPattern 选区被误认成新划词；壳/面板窗口（面板顶层类 `FloatLitePanel`，点击实际命中 msedgewebview2 子窗口）未从捕获中排除。
- 修复（017）：`selection/mod.rs` 在 LeftDown 记录、LeftUp 跳过落在这类自身窗口的点击（`WindowFromPoint → GetAncestor(GA_ROOT)` 后按 PID 或 `PANEL_WINDOW_CLASS` 判定；面板类常量由 `panel_child.rs` 导出共用）；从自身窗口起手拖到外面松手同样不捕获。
- 避免回退：新增全局鼠标触发时先排除 FloatLite 自身窗口（含面板子进程）；改 `FloatLitePanel` 类名要同步常量。不要用窗口标题识别；不要跳过 `outside_press()`（点外部仍应收起未固定卡片）。

## 图片预览一直加载 / 自定义协议图片 URL 写错 scheme

- 现象：预览遮罩能打开，但图片不显示；原实现拼出的 URL 是 `floatlite://localhost/image/<token>`，与页面基址不一致。
- 原因：本仓库 wry 自定义协议在 WebView2 中的实际基址是 `http://floatlite.localhost`（`INDEX_URL` 也用该地址）；前端 `validSrc` 之前只认 `floatlite://localhost/image/` 前缀，导致合法 URL 也被丢弃。
- 修复：`src/panel_child.rs` 的 `set_preview_bytes` 改为返回 `http://floatlite.localhost/image/{token}`；`frontend/src/store/ai.ts` 的 `validSrc` 接受 `http://floatlite.localhost/image/` 或 `data:image/png;base64,`（仅 `--dev-url` 开发模式回退）。自定义协议只对当前 token 返回 `image/png` + `Cache-Control: no-store`，旧 token 404。
- 避免回退：新增自定义协议 URL 前先对齐 `INDEX_URL` 基址，并在 VM / 真机实际打开预览；单测只覆盖协议解析与 PNG 解码，不覆盖 WebView2 的 base URL。

## 悬浮球不可见（窗口存在、visible=True、ULW 返回成功，但截屏/命中测试都是底层窗口）

- 现象：`GetWindowRect` 正常、`ex=0x8080088`、`IsWindowVisible=True`、`UpdateLayeredWindow` 返回 True(err=0)，但桌面上看不到球，`WindowFromPoint` 命中底层窗口。
- 两个触发条件（本机 Windows 11 build 26300 实测）：
  1. 在 `CreateWindowExW` 创建时就带 `WS_EX_LAYERED`；
  2. `UpdateLayeredWindow` 的 `pptDst` / `pptSrc` 传 `NULL`（即使窗口已有一个正常矩形）。
- 修复（见 `src/orb.rs`）：创建时**不带** `WS_EX_LAYERED`；创建成功后 `GetWindowLongPtrW(hwnd, GWL_EXSTYLE) | WS_EX_LAYERED` 再 `SetWindowLongPtrW`；`UpdateLayeredWindow` 显式传 `POINT { x: rect.left, y: rect.top }`（dst）和 `POINT { x: 0, y: 0 }`（src）。另一项对照：WinForms 的 `AllowTransparency` 走的是 `SetLayeredWindowAttributes(LWA_ALPHA)`，不是 ULW，不能作为验证 ULW 的参照。
- 避免回退：不要在 `CreateWindowExW` 的 ex style 里加回 `WS_EX_LAYERED`；不要省略 `pptDst/pptSrc`。若再次出现，先用 `probe` 脚本验证（历史排查脚本已删除，可照 decision-log D004 复现）。

## 关闭面板后常驻壳内存不降（~64 MB WorkingSet / ~36 MB PrivateBytes）

- 现象：`mem.ps1` 显示 `webview2=0`（子进程已退出），但 `floatlite` 的 WorkingSet 仍 ~64 MB、PrivateBytes ~36 MB，等待 5 s 也不回落。
- 原因：WebView2 控制器/环境对象释放后，宿主堆里的页面不会立刻还给 OS（保留在进程提交/工作集里）。
- 修复：`src/main.rs` 的 `close_panel` 在 `drop(self.panel.take())` 之后调用 `EmptyWorkingSet(GetCurrentProcess())`。实测 5 次开合后 WorkingSet 3.41–3.54 MB、私有工作集 1.15–1.51 MB、无增长；PrivateBytes 仍约 36 MB。
- 注意：`EmptyWorkingSet` 需要 `PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA`（0x500）权限才生效（用进程外工具做同样的操作时注意权限）。私有提交的 36 MB 是 003 的待评估项。

## PowerShell 5.1 报“字符串缺少终止符”或乱码

- 原因：含中文的 .ps1 没有 UTF-8 BOM，Windows PowerShell 按 ANSI 代码页解析。
- 修复：保存为 UTF-8 with BOM（例如 `[IO.File]::WriteAllText($p, $text, [Text.UTF8Encoding]::new($true))`）；`.editorconfig` 已声明 `[*.ps1] charset = utf-8-bom`。

## PowerShell 里 FindWindowW 找不到窗口

- 现象：进程存在、窗口确实在，但 `FindWindowW('FloatLiteOrb', $null)` 返回 0。
- 原因：PowerShell 把 `$null` 编组为空字符串，相当于按空标题匹配。
- 修复：传 `[IntPtr]::Zero`（C# P/Invoke 签名用 `IntPtr title` 或 `[NullString]::Value`）。

## 用 PowerShell 量到的窗口坐标比实际小（96 DPI 虚拟化）

- 现象：屏幕是 2560×1600 / 144 DPI，脚本却报 orb 是 64 px、位置 (1619,931)。
- 原因：PowerShell 默认 DPI-unaware，系统对窗口坐标做了虚拟化。
- 修复：先 `SetProcessDpiAwarenessContext([IntPtr](-4))` 再调用 `GetWindowRect` / 截屏，才是物理坐标 (2428,1396,2524,1492)。

## cargo 不是内部或外部命令

- 原因：Rust 工具链不在当前 PATH（本机在 `%USERPROFILE%\.cargo\bin`）。
- 修复：`$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"`；`scripts\check.ps1` 已自带这一步。

## build.rs panic：frontend/dist/index.html 不存在

- 原因：前端产物通过 `include_str!` 嵌进二进制，而 `frontend/dist` 被 .gitignore 忽略。
- 修复：先 `pnpm --dir frontend install --frozen-lockfile` 再 `pnpm --dir frontend build`，然后 cargo build；或者直接跑 `scripts\check.ps1`。

## 内联 PowerShell 管道跑 cargo 时出现 NativeCommandError / 退出码 1

- 原因：Windows PowerShell 5.1 会把原生命令写到 stderr 的内容（如 `Compiling ...`）当错误记录；在带 `2>&1 |` 的管道里会冒出红色报错并可能影响 `$LASTEXITCODE` 判定。
- 修复：以 `Finished \`release\` profile` 和 `scripts\check.ps1` 的最终 `CHECK OK` 为准；需要中间输出时加 `--quiet` 或用 `cmd /c`。

## 面板打开时内存或启动延迟超预算

- 现象（001 实测）：面板打开时私有工作集合计 114.28 MB、PrivateBytes 188–221 MB、WorkingSet 388–408 MB；热键→面板可见 1.3–2.0 s；关闭后宿主 PrivateBytes 仍 ~36 MB。
- 这是已知缺口，不是故障：记录在 `LOG.md` 遗留，输入到 003（WebView2 启动参数、独立 panel host 进程、加载占位等）。

## 发送到 wry IPC 的中文/特殊字符异常

- 约定：前端只用 `JSON.stringify({ cmd })` 发送白名单命令，Rust 侧用 `serde_json` 解析并只认 `close/ping/drag`；不要直接在 Rust 里拼 JS 字符串（`ping` 的 JS 是常量，无注入面）。

## `log::set_boxed_logger` 编译失败（log 0.4）

- 现象：只写 `log = "0.4.35"` 时编译报 `set_boxed_logger` 不可用/需要 `std` feature。
- 修复：`Cargo.toml` 写 `log = { version = "0.4.35", features = ["std"] }`。

## PowerShell 调 Win32 时 `[UIntPtr]` 无法从 Int32 转换

- 现象：`latency.ps1 -Direct` 报 `Cannot convert the "1" value of type "System.Int32" to type "System.UIntPtr"`。
- 修复：P/Invoke 签名的 `wParam` 直接用 `uint`（值 1 在 64 位上安全），PS 侧传 `[uint32]$HOTKEY_ID`；或者显式构造 `[UIntPtr]::new([uint64]$n)`。

## 开发模式页面没有 `window.ipc` / Live Server 不行

- 现象：浏览器直接开 Vite 页面，点“测试 Rust 桥接”提示“当前环境没有 IPC 通道”。
- 原因：`window.ipc` 由 wry 的 WebView2 注入，只有常驻壳里的 WebView2 才有；VSCode Live Server 只会服务静态文件，不编译 Vue SFC / TypeScript。
- 修复：用 `pnpm --dir frontend dev` 起 Vite，再以 debug exe `--dev-url http://127.0.0.1:5173/` 打开；release 构建会拒绝 `--dev-url`。

## 静态设计页 `<style>` 被逐字符拆行（样式失效 / 高度爆炸）

- 现象：`frontend/design/screens/settings.html` 未样式化，`states.html` / `native.html` 渲染高度分别到 7111 / 9901，疑似布局崩坏。
- 原因：生成脚本写内联 `<style>` 时把 CSS 按字符切分并逐字符换行；字符之间的换行让选择器/属性变成 `b o d y { … }` 之类无效 CSS，样式整体失效。
- 修复：删除 `<style>` 内的 CR/LF（保留全部声明），HTML 标记不变；修复后行数 empty/chat/history/settings 为 44/59/79/88，states/native 为 319/173。
- 如何避免回退：生成静态 HTML 时把 CSS 当作字符串/声明行数组写入，不要做字符级切分；生成后打开页面检查 `scrollWidth/scrollHeight`、关键元素尺寸与控制台错误。

## 图集缩略图加载失败或被裁切（静态设计页）

- 现象一：`index.html` 中 4 张主稿缩略图 `naturalWidth=0`，其余图正常。
- 原因：截图脚本复制预览时多加了前缀（`preview/screen-002-screen-empty.png`），而 HTML 引用 `preview/screen-empty.png`。
- 修复：统一预览文件名为 `frontend/design/preview/screen-{empty,chat,history,settings}.png`；修正 `floatlite-shot-screens.mjs` 的复制目标，删除旧重复 `preview/002-states.png`、`preview/002-native.png`。
- 现象二：缩略图显示为局部放大/裁切（例如只看到单个字母）。
- 原因：`<img>` 同时有 `width=840 height=1200` 属性，CSS 设了 `width:100%; aspect-ratio:420/600; object-fit:cover` 但缺 `height:auto`，固定高度与宽度属性冲突。
- 修复：`.shot img` 改为 `width:100%; height:auto; aspect-ratio:420/600;`（不需要 object-fit）；修复后图集高度 3049 → 2247。
- 如何避免回退：改图集后同时检查 `naturalWidth`、实际渲染宽高与整页 `scrollHeight`。

## 输入框聚焦时出现方形蓝框、穿透圆角 composer（`.panel :focus-visible` 特异度冲突）

- 现象：点击圆角输入区后，textarea 自身画出与容器不贴合的方形蓝色焦点框，看起来像穿模。
- 原因：`kit.css` 的 `.panel :focus-visible` 特异度为 (0,2,0)，高于 `.composer-input { outline: 0; }` 的 (0,1,0)，因此对 textarea 的 outline 重置没有生效；默认浏览器 outline 沿用了方形盒子。
- 修复：在 `.panel` 下对 `.composer-input` / `.input` / `select` / `textarea` 的 `:focus-visible` 显式设 `outline: none`；焦点高亮改由 `.composer:focus-within` 的描边 + `--focus-ring`，以及 `.input:focus` 自身的 border/box-shadow 承担。
- 如何避免回退：不要用覆盖整个面板的 `:focus-visible` 统一画所有控件的 outline；输入控件优先用容器或自身边框表达焦点。

## 设置页增加内容后底部被裁（`.settings-body` 内容不滚动）

- 现象：新增“AI 配置”入口后，设置页底部“关于”卡片被裁切；`scrollHeight=540`、`clientHeight=526`，但容器没有滚动条。
- 修复：压缩 `.settings-body` 的 `gap`（14 → 12 → 8），让 5 个分区在 526px 可用高度内完整显示；若后续再加设置项，应引入滚动或折叠而不是继续压间距。
- 如何避免回退：改设置页后用脚本比较 `.settings-body` 的 `clientHeight` 与 `scrollHeight`，两者相等才算完整可见。

## 改 CSS 类名后页面高度暴涨（HTML class 没跟着改）

- 现象：把图集主界面网格从 `.grid-4` 改成 5 列 `.grid-5` 后，`scrollHeight` 从约 2247 变成 10497，5 张卡竖排。
- 原因：替换只改了 CSS 选择器里的 `.grid-4`（带点），HTML 里的 `class="grid-4"` 不含点，未匹配到替换，导致卡片落到无样式单列布局。
- 修复：同时把 HTML 的 `class="grid-4"` 改为 `class="grid-5"`；修复后图集 1440×2165。
- 如何避免回退：类名变更后检查 `grep` 结果和整页 `scrollHeight`/截图，不要只看 CSS 文本。

## 主标识气泡偏小（`.mark svg` 固定 11px 与 16/24 构造不一致）

- 现象：设计中 `.mark` 是 22px tile，但 `kit.css` 把内部 SVG 固定为 11px，气泡实际只有 tile 的约 1/3，而规范要求 16/24（2/3）；界面、图集与图标预览看起来不是同一枚标识。
- 修复：`.mark svg`（包括 `.sm/.lg/.xl` 与 native 各 `ms-*`）改为 `width:100%; height:100%`，让 24 网格的气泡按 tile 缩放；`sheet-02.html` / `index.html` / `native.html` 同步。应用图标由 `scripts/gen_icon.py` 直接按 24 网格绘制。
- 如何避免回退：修改主标识容器尺寸时，同时检查内部 SVG 是否填满，并用 native 页的 16–64 图标与界面 mark 对照。

## 运行时图标已换但 exe 文件图标未变（无 RT_ICON / 无 rc.exe）

- 现象：更新 `assets/icon.ico` 并重建后，窗口与托盘图标来自 `include_bytes!` 已更新，但 `target/release/floatlite.exe` 在资源管理器里仍显示默认程序图标。
- 原因：001 的构建链没有向 exe 嵌入 RT_ICON / RT_GROUP_ICON；当前环境也没有 `rc.exe` / `llvm-rc`，仅改 ICO 文件不会改变 PE 资源。
- 处理：a) 现状下只有运行时窗口/托盘会用新图标；b) exe 图标、桌面/开始菜单快捷方式留给 003 的构建资源步骤（或另立小任务）处理；不要仅凭 `assets/icon.ico` 更新声称资源管理器图标已变。

## 展示板骨架屏透明 / 缺样式（引用了未定义的 CSS 变量）

- 现象：`quick-window.html` 的快窗接续骨架屏只有布局，没有可见的灰块；浏览器控制台无报错。
- 原因：`.skeleton-avatar` / `.skeleton-line` 使用 `background: var(--skeleton)`，而 002 的 `tokens.css` 没有定义 `--skeleton`；无效值让背景回退为透明。
- 修复：改用已有 `var(--surface-3)`；避免在展示板里写未定义的 token 名。
- 如何避免回退：新增样式引用变量前先在 `tokens.css` 搜索；用 CDP 检查元素 `backgroundColor` 不只是看截图。

## 展示板里的 alert 图标被拉成巨大方块（SVG 直接做 flex 子项）

- 现象：`quick-window.html` QW-3 的 alert 图标撑满整行，文字被挤到下方。
- 原因：`.alert-icon` 的尺寸规则期望包一层 `<span>`，但 HTML 直接把 `<svg>` 作为 flex 子项，`width/height` 未受约束。
- 修复：改为 `<span class="alert-icon"><svg …></svg></span>`，按组件样式包一层容器。
- 如何避免回退：复用组件样式时先对照既有 HTML 结构；图标一律放进带尺寸的容器。

## 固定 600 高面板内容悬空 / 底部按钮不贴底（`.frame .view` 不伸展）

- 现象：`quick-window.html` QW-1/2 与 `onboarding.html` 的 `.frame` 高 600，但内容只占上半部，底部操作区悬在中间。
- 原因：`.frame` 内的 `.view` 没有 `flex: 1`，`.panel` 的纵向布局没把剩余高度交给内容区。
- 修复：在对应页面加 `.frame .view { flex: 1; min-height: 0; }`。
- 如何避免回退：固定高度面板里，中间内容区必须能伸展且 `min-height: 0` 防止溢出；改完用截图看底部对齐。

## 悬浮球小尺寸状态气泡溢出（`.orb svg` 固定宽度）

- 现象：`menus.html` MEN-3 尝试用 44px 悬浮球，但白色气泡仍按 58px SVG 绘制，溢出圆外。
- 原因：`.orb svg { width: 58px }` 是固定值，没有跟随 `--orb-size` 或容器尺寸。
- 修复：五个状态统一为 64px（`--orb-size: 64px`），与规范尺寸一致；若要更小需让 SVG 跟随容器而不是写死。
- 如何避免回退：改变组件尺寸时同时检查内部绝对尺寸；悬浮球规范就是 64 逻辑像素，展示页不要临时缩成 44。

## 图标实验室大尺寸卡片被裁 / 溢出（128 / 256 原尺寸卡片）

- 现象：`icon-lab.html` ICON-2 的 128 / 256 预览图超出卡片边界被裁切，整页高度也被撑开。
- 原因：首行 16–64 的卡片宽度是按小尺寸设计的，直接塞入 128/256 原尺寸图必然溢出。
- 修复：首行只保留 16–64；新增 `.icon-big-row` / `.icon-big` 单独展示 128 原尺寸与 256 按 160px 比例预览，并标注“按比例预览”。
- 如何避免回退：展示原始尺寸资产前先确认真实尺寸与卡片宽度；大图走单独行或按比例缩放。

## 展示板菜单被容器裁掉（`.messages` 底部留白不足）

- 现象：`content.html` CNT-2 的“更多”向上展开菜单只显示一部分，下面被面板裁掉。
- 原因：`.frame` 固定高度，消息列表的底部 `padding-bottom` 只有 164px，不足以容纳展开的 `.menu`。
- 修复：该场景的 `.hover-panel .messages` 底部留白增大到 276px；菜单完整显示。
- 如何避免回退：静态展示向上弹出的菜单时，给容器预留足够底部空间；改完重新截图检查菜单四边。

## 003 实测排障记录（快窗点击 / PowerShell 管道 / WebView2 失败模拟 / 骨架屏）

- **PowerShell 向快窗 PostMessage 模拟鼠标点击无效**：`PostMessageW(hwnd, WM_LBUTTONDOWN, 1, MAKELPARAM(x,y))` 返回 true、窗口可见、坐标与布局一致，但快窗无任何动作（日志无 `panel: retry requested` / 关闭事件）。改用真实输入——`SetProcessDPIAware` → `SetCursorPos(x, y)` → `mouse_event(2)`（按下）+ `mouse_event(4)`（抬起）——后重试/退出按钮均生效。原因未完全定位（疑似 DPI 虚拟化坐标或该消息未被当作真实点击处理）；测试快窗交互一律用真实鼠标输入，并先确认窗口 rect 为物理像素。
- **PowerShell 脚本启动 GUI 应用导致 `| Out-String` 永久挂起**：用 `ProcessStartInfo UseShellExecute=false` 启动的 floatlite 会继承 stdout 管道句柄；外部 `powershell -File script.ps1 | Out-String` 在脚本结束时仍等 EOF，直到 app 被杀死。规避：测试脚本先结束 app，或把脚本输出重定向/写入文件再单独读取。
- **稳定模拟 WebView2 初始化失败**：启动前设置环境变量 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER=C:\\does-not-exist-floatlite`（指向不存在目录）。子进程日志出现 `ERROR panel: fatal: 创建 WebView2 失败：WebView2 error: WindowsError(Error { code: HRESULT(0x80070002), message: "系统找不到指定的文件。" })`；壳随之 `panel: child failed` + `panel: aborting child pid=… (child failed)`，快窗切 QW-3。该场景下错误文案与按钮必须在原生 GDI 中绘制，不能依赖 WebView。
- **骨架屏 0 ms 闪切**：`__floatliteShown` 由子进程在页面加载完成后调用，`App.vue` 立即切 ready 会让 QW-2 骨架屏来不及显示；改为收到 `__floatliteShown` 后延迟 180 ms 再切空态（`revealTimer`，组件卸载时清除）。
- **日志文件共用**：壳与面板子进程写同一个日志文件，按 `shell:` / `panel:` 前缀区分；`--panel-idle-seconds 2` 时可见 `panel: closed (toggle), idle timeout=2s` → `hidden` → `suspended (generation N)` → `destroying child pid=… (idle timeout)` → `quit requested` → `exiting` 的完整顺序。

## 004 前置实测排障记录（页面就绪握手 / 缩放 / 圆角角部）

- **面板窗口可见却一直停在骨架屏**：show 时调用的 `window.__floatliteShown()` 可能早于页面就绪而丢失；wry 的 `PageLoadEvent::Finished` 来自 `NavigationCompleted`，不代表 Vue 已挂载。页面在 show 之后加载 / 重载时，`on_page_finished` 若因 `self.ready` 直接 return，前端 `loading` 就永远为 true。修复：前端挂载后发 IPC `ready`（`Command::PageReady`）；`do_show` 与 `on_page_finished`（仅 visible 时）都调 `notify_frontend_shown()`；`__floatliteShown` 幂等并保留 180 ms 骨架过渡。`PageReady` 可能先于 `show`（release）或晚于 `show`（dev 热重载），两条路径都要覆盖。
- **无边框可缩放窗口**：`WS_POPUP | WS_THICKFRAME` 配合 `WM_NCCALCSIZE`（wParam != 0 时返回 0）可去掉非客户区边框并保留系统尺寸循环；不处理会留下系统边框 / 标题栏。`WM_GETMINMAXINFO` 设 `ptMinTrackSize = layout::min_panel_size(dpi)`（360×480 逻辑像素）与 `ptMaxTrackSize = 当前显示器工作区`。wry 已在父窗口子类里处理 `WM_SIZE` 并设置 WebView2 bounds，本进程处理 `WM_SIZE` 时只需重算圆角区域；`WM_EXITSIZEMOVE` 后做工作区 clamp 并上报 `geometry`。
- **圆角窗口的角部把手拖不动**：`SetWindowRgn` 的 20 CSS px 圆角会裁掉外接正方形四角；按在角点外接正方形的角落（例如窗口右下角正像素点）在裁剪区外，没有命中测试，也不会有 `resize` 日志。把拖动起点放在圆角内侧可见弧区（144 DPI 半径 30 px），或在界面设计上让角部把手内缩；这不是缩放逻辑失效。四边把手不受影响。
- **保存 / 拖动后窗口“自己跳”**：`layout::clamp_panel_rect` 先限制尺寸再夹位置；当窗口超出工作区时是**平移整个窗口**回到工作区，不是压缩高度 / 宽度。因此 SW 溢出拖动会看到 top 上移（如 `geometry clamped live to (982,472 1255x1056)`），而尺寸保持；打开时保存的 top 也可能被夹到 `work.bottom - height`。验收时按“窗口完全在工作区内、尺寸在 [最小, 工作区] 内”判断，不要假设只改被拖的边。

## 004 实测排障记录（密钥脱敏 / SSE mock / Markdown / WebView2 自动化 / mem.ps1）

- **AI IPC 日志泄露密钥与 prompt**：`src/panel_child.rs:516` 的 `log::info!("ipc: {command:?}")` 会打印 `AiRequest` 的 Debug；旧实现 `#[derive(Debug)]` 使 `ConfigSave` / `ConfigTest` 的 key 明文、`Send` 的 prompt 全文进入日志。修复：在 `src/ai/protocol.rs` 手写 `impl Debug for AiRequest`，ConfigSave / ConfigTest 的 key 显示为 `Some("[redacted]")` / `None`，Send 只显示 `text_chars`，HistoryList 只显示 `has_query`，KeyGet 不显示密钥；补单测 `request_debug_redacts_secrets_and_prompt`。必须重建并重启 release 才生效；旧的含密钥日志已删除，收尾扫描仓库 / 日志 / 历史 / 配置 / 截图均无测试密钥。教训：含密钥或用户内容的协议类型不要直接 derive Debug。
- **本地 mock SSE 导致 60 s 超时**：mock 的 chunked 响应在 `data: [DONE]` 后若没有终止块 `0\r\n\r\n` 且保持连接，WinHTTP 会一直等到 60 s receive timeout，UI 报「回答失败 / 请求超时」；给 mock 加终止块、`Connection: close` 并在 `[DONE]` 后关闭连接后正常结束。旧 mock 还把 SSE JSON 中的反引号过度转义成 `\``，使 Markdown 行内代码显示异常；修正 JSON 编码后正常。应用侧超时 / 重试路径本身工作正常（错误条 + 重试按钮）。
- **markdown-it 安全边界**：`frontend/src/lib/markdown.ts` 使用 `MarkdownIt({ html: false, linkify: true, breaks: true, typographer: false })`；`link_open` 只把 http/https 渲染为 `span.md-link`（点击复制），其余加 `is-blocked`；`image` 永远只输出 `[图片：alt]` 占位，不产生 `<img>`；`fence` 转义代码并附复制按钮。实测 `<script>` 以纯文本显示、`javascript:` 链接不成锚点、远程图不加载、代码块复制为原文。前端当前无单元测试脚本（`package.json` 仅 typecheck/build），安全回归需保留实机 / 浏览器样例。
- **WebView2 面板真机自动化限制**：`mcp__windows__Snapshot({use_dom:true})` 对 wry 面板只返回窗口树，不返回 DOM 元素，需截图 + 区域裁剪 + 坐标换算；`mcp__windows__Type` 对 password input 可能落到 DocumentControl，改用 Click → Clipboard set → Ctrl+V（密码框显示圆点）；`mcp__windows__Screenshot` 的 `save_path` 若已存在会报 `File exists`，先删除再保存；`mcp__windows__Wait` 在 `run_code` 中会拖到超时，改用 `tools.pwsh` 的 `Start-Sleep -Milliseconds`；全屏截图上的视觉 y 坐标易误读，先裁剪目标区域并按返回的 origin / scale（144 DPI 为 1.333）换算。
- **mem.ps1 只统计一个 floatlite 漏掉壳**：面板打开时有壳与 `--panel` 两个 `floatlite` 进程；旧脚本 `Get-Process -Name floatlite | Select-Object -First 1` 若选到 `--panel`，其进程树不含壳，统计值偏小（如 7 进程而非 8 进程）。已改为 `$roots = @(Get-Process -Name $Name -ErrorAction SilentlyContinue)` 并把所有根加入集合后再递归后代；实测打开面板输出 8 进程。脚本含中文需保持 UTF-8 with BOM。
- **空闲销毁只销毁面板子进程**：生成由壳内 AI 引擎继续执行并落库；`WorkerEvent::Finished` 会 `take()` 掉 active 会话，因此生成完成后且面板已空闲销毁时，重开 `Sync` 的 `active_session` 为 null，前端显示「新会话」空态（结果在历史中，见 ISSUE-0009）；生成进行中隐藏或销毁后重开则能恢复流式。验收长流时先确认「仅隐藏」还是「隐藏 + idle 销毁」，并对照 mock 完成时间。

## 2026-12-18 台账清理实测排障记录（exe 图标 / 悬浮球分层窗口 / 自动化坐标）

- **exe 文件没有 RT_ICON**：仅靠托盘 `LoadIconW` / `include_bytes!` 不会让 exe 自身带图标资源。`build.rs` 的 `embed_icon()` 先写 `1 ICON "<存在路径>"` 到 OUT_DIR/floatlite-icon.rc（ICO 路径转正斜杠），再用 `rc.exe /nologo /fo floatlite-icon.res floatlite-icon.rc` 编译，输出 `cargo:rustc-link-arg-bins=<res>` 交给链接器；同时 `rerun-if-changed=assets/icon.ico`。`find_rc()` 依次查 `RC` 环境变量、PATH、`WindowsSdkDir\bin`、`Program Files (x86)\Windows Kits\10\bin\<最新版本>\<host_arch|x64|x86>`，找不到时 panic 并提示安装 SDK / 设置 RC。验证用 `LoadLibraryExW(exe, null, LOAD_LIBRARY_AS_DATAFILE)` 枚举 RT_GROUP_ICON（应为 9 组）与 RT_ICON，并与 ICO 内各档 SHA 比对；不要只看 Explorer 图标缓存。
- **分层悬浮球窗口的阴影与点击区域**：ULW 分层窗口只显示位图范围，窗口矩形必须包含透明阴影/光环边距（当前视觉圆 64 逻辑 px + 两侧各 48 逻辑 px 透明边距）；若命中测试使用整个窗口矩形，阴影区也会拦截点击并挡住下层窗口。只在可见圆内响应（`inside_orb`），命中外部返回 `HTTRANSPARENT` 透传；面板定位使用 `orb::visual_rect`（仅可见圆），不要用 `GetWindowRect`，否则面板会远离悬浮球或与其重叠。
- **`WM_MOUSELEAVE` 的导入路径**：windows 0.101 中 `WM_MOUSELEAVE` 位于 `windows::Win32::UI::Controls`（不在 `WindowsAndMessaging`）；`TrackMouseEvent` / `TME_LEAVE` / `TRACKMOUSEEVENT` 位于 `UI::Input::KeyboardAndMouse`。放错模块会编译报找不到；进入鼠标时需调用 `TrackMouseEvent` 才能收到离开消息，否则悬停态不会复原。
- **PowerShell 模拟鼠标在 150% DPI 下不生效**：DPI-unaware 的 PowerShell 里 `GetWindowRect` 返回逻辑坐标（乘 1.5 才是物理坐标），`SetCursorPos` / `mouse_event` 也受虚拟化影响，按下事件可能落到别处；自动化用真正的 MCP `Click` / `Move`（物理坐标），或先 `SetProcessDpiAwarenessContext`。需要稳定抓「按下」状态时，用 `PostMessage(hwnd, WM_LBUTTONDOWN, 1, MAKELPARAM(x, y))` 发到目标窗口，再发 `WM_LBUTTONUP`；坐标用客户区逻辑坐标（如客户区中心）。
- **几何单测颜色点落在白色气泡上**：悬浮球中心是白色气泡，断言中心像素为松石色会失败；单测使用圆内但避开气泡的纯色点，并检查角落 alpha=0 与预乘 alpha。

## 2026-12-18 · 005 实测排障记录（GDI 抓屏 / 原生对话框 / 配置 BOM / 自动化坐标 / 缺图报错）

- **GDI BitBlt 抓屏的边界**：`src/capture.rs` 用 `SM_XVIRTUALSCREEN / SM_YVIRTUALSCREEN / SM_CXVIRTUALSCREEN / SM_CYVIRTUALSCREEN` 取虚拟屏幕并集再 `BitBlt`，实测单屏 2560×1600@150% 正常（选区确认 279×198、222×223 等裁剪结果正确）。BitBlt 不包含鼠标光标，抓不到硬件覆盖 / 受保护内容；HDR、独占全屏、多显示器不同缩放未实测，可能出现黑屏或尺寸偏差。需要这些场景时再评估 WGC / DXGI，不要在没有实测的情况下声称支持。
- **PowerShell 5.1 写 config 带 BOM 会被忽略**：测试时用 `Set-Content -Encoding UTF8` 写 `%LOCALAPPDATA%\FloatLite\config.json` 会写入 BOM（EF BB BF），程序读取失败后像没有配置一样；改用 `[IO.File]::WriteAllText($path, $json, [Text.UTF8Encoding]::new($false))`。测试前备份真实 config，测试配置指向本地 mock，收尾按字节恢复并确认首字节不是 BOM；凭据管理器中的 key 不要动。
- **自动化坐标：截图是预览，UIA 才是物理坐标**：`mcp__windows__Screenshot` 返回的图片为 1728×1080 预览，而桌面是 2560×1600，预览像素乘 1.481481 才是物理坐标；按视觉估计点击容易偏（如「保存图片」按钮预览 y≈389 → 物理 y≈576）。WebView2 面板可用 `Snapshot({ use_vision: false, use_ui_tree: true, use_dom: false })` 取 UIA 树，按钮 / 菜单项直接给出物理坐标与名称（如「添加内容」、菜单项「截图提问」）；004 记录的 `use_dom:true` 只返回窗口树，两者不要混淆。
- **选区覆盖窗不一定拿到前台键盘焦点**：截图选区窗口打开时，`Shortcut("enter")` 可能仍发给原前台窗口（实测发给了 DSH，选区未确认）；要确认选区就点击覆盖窗的「确认」按钮（物理约 (1363,1313)），或先确保覆盖窗在前台。用日志 `capture: confirmed WxH` 验证，不要只看按键调用成功。
- **原生文件对话框放在 `--panel` 子进程**：`src/panel_child.rs` 的 `pick_open_image` / `pick_save_png` 使用 `GetOpenFileNameW` / `GetSaveFileNameW`，owner 为面板窗口，带 `OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR`，保存再加 `OFN_OVERWRITEPROMPT`，`lpstrDefExt` 设为 `png`；打开过滤器只列 png / jpg / jpeg / webp / bmp。上传先查 16 MB 再 base64，经行 JSON 发给壳（`MAX_UPLOAD_CHARS = 24_000_000`，只允许 base64 字符），壳解码后由 `imaging` 校验 16 MB / 16000 px；保存由子进程直接读 `HistoryStore` 原图再写到用户选择位置。这样避免跨进程模态 owner 与壳侧额外磁盘访问，但不要静默把文件写到未选择路径。
- **历史图片缺失不能降级成纯文本**：`src/ai/engine.rs` 的 `build_chat_body` 已改为返回 `Result<String, String>`；历史记录有 `image` 但原图文件不在时，日志 `ai: 会话图片缺失：<file>` 并返回「会话图片缺失，无法带图发送：<file>」，`send` 将其作为错误上报，不静默发纯文本。新增断言在 `builds_multimodal_body_for_image_messages` 中；以后改图片存储路径要保留此行为。

## 2026-12-18 · 005 收尾排障记录（选区双缓冲 / 共享屏幕计时 / PNG 编码 / 测试进程名）

- **选区覆盖窗拖动 / 缩放闪烁**：`src/ui/region.rs` 原先在 `WM_PAINT` 中先画 dimmed 层 / 选区原图 / 工具条再直接输出，刷新多次导致闪烁。改为懒创建 `BackBuffer`（`CreateCompatibleDC` + `CreateCompatibleBitmap`，Drop 时选回旧位图并删除对象），每帧在离屏 DC 合成 dimmed + 原图 + overlay，最后一次 `BitBlt` 到窗口 DC；拖拽新建阶段只画虚线框，不画 8 把手 / 标签 / 工具条，松手后再补画。
- **共享屏幕计时分解**：`src/app.rs` 用 `capture_started: Option<Instant>` 记录从 `begin_capture` 起的各阶段（`capture: grabbed ... in ... ms (+...)`、`encoded`、`restore requested`、`attachment dispatched`）；`src/capture.rs` 打印 `capture: bitblt ... ms, copy ... ms`；`src/panel_child.rs` 在附件 script 下发成功后打印 `panel: pending attachment delivered`。实测 2560×1600@150%：BitBlt ~74–107 ms、抓屏总延时 120 ms、PNG 编码 54–56 ms、面板显示 54–65 ms；点击→附件 329–377 ms（基线 651 ms）。
- **CAPTUREBLT 与抓屏延时**：`CAPTURE_DELAY_MS` 从 160 降到 120，保留 `SRCCOPY | CAPTUREBLT`（包含分层窗口，如悬浮球）；去 CAPTUREBLT 仅快约 8–56 ms，不值得失去分层窗口截图能力。若将来需要进一步压缩，先测目标机器的 BitBlt 波动，不要只按单次日志调低延时。
- **PNG 编码选型**：`image` 0.25 默认 `Fast + Adaptive`，2560×1600 合成图约 205 ms。`src/imaging.rs` 改为 `PngEncoder::new_with_quality(..., CompressionType::Fast, FilterType::Up)`，合成图约 26 ms、实拍抓屏 54–56 ms（PNG ~1.12 MB，体积可接受）；`FilterType::None` 虽约 72 ms 但体积暴涨到 ~16 MB，`Fast+Sub` 体积 ~3.9 MB 且未更快，故不选。
- **测试进程名与隔离**：`scripts/test-launch.ps1` 只检查名为 `floatlite` 的进程，测试 exe 必须命名为 `floatlite.exe` 且置于独立目录再用 `-ExePath` 启动；若复制成 `floatlite-baseline.exe`，单实例守卫与进程检查都会漏。清理测试残留用 `Get-CimInstance Win32_Process | Where-Object { $_.Name -like 'floatlite*' } | Stop-Process -Force`。隔离目录为 `%TEMP%\FloatLite-test\FloatLite`，默认每次启动重建。
- **Windows-MCP 自动化细节**：`mcp__windows__Wait` 的 `duration` 必须为整数秒（0.5 会报 validation error）；拖拽用 `Move` 的 `from_loc + loc + drag`；`Screenshot` 的 `save_path` 保存返回的预览尺寸（如 1728×1080）而非原始 2560×1600，需要原始像素时另行处理。要验证动效（是否闪烁），静态截图不够，可用 Pillow `ImageGrab` + ctypes 鼠标模拟录 GIF（注意 DPI-aware）。

## 2026-12-18 · 005 收尾回归排障记录（top-down DIB 的 YSrc / 并行隔离测试）

- **选区缩放时预览显示错误纵向 band**：`StretchDIBits` 对 top-down DIB（`biHeight<0`）只会按 top-down 画目标行，`XSrc/YSrc` 仍以底边为原点；`src/ui/region.rs` 之前选区源 Y 传 `sel.y`，实际取源 `[h - sel.y - sel.h, h - sel.y)`，导致选区内容错误纵向平移，观感像「首次画面按比例放大缩小」。修复：`preview_source_y(h, sel) = h - sel.y - sel.h` 只用于选区源 Y，目标 Y 仍 `sel.y`；整幅 dimmed 不受影响。排查可用 16×10 小图 ctypes 探针稳定复现；单测 `preview_source_y_maps_top_down_selection_from_bottom_origin`。
- **已有 dev 实例时的 release 隔离验证**：`scripts/test-launch.ps1` 会拒绝任何名为 `floatlite` 的进程。不要为此关闭用户正在调试的实例；复制 `target\release\floatlite.exe` 并把唯一字符串 `Local\FloatLite.Shell` 等长替换为独立互斥名（如 `Local\FloatLite.Test1`）作为临时副本，再用 `-NoLaunch -ExePath <副本>` 准备独立数据目录并设 `LOCALAPPDATA` 启动；测试后停止副本进程并确认用户实例仍存活，临时副本不要入库。
## 2026-12-18 · 006a 实测排障记录（结果卡换行 / Esc / UIA 内存 / 系统选区工具条）

- **结果卡正文每字一行**：`GetTextExtentExPointW` 在 windows 0.101 的最后一个参数 `lpsize` 不能传 NULL；传 NULL 时调用失败返回 0、`fit=0`，`src/ui/selection.rs` 的 `wrap_paragraph` 退化为每次只取 1 个字符（日志 `lines=142, first=(0,1)`）。修复：`let mut size = SIZE::default(); GetTextExtentExPointW(..., Some(&mut fit), None, &mut size);`。以后用 `GetTextExtentExPointW` 做排版要传有效 `SIZE` 指针，不要传空。
- **Esc 合成按键关不掉工具条**：每 80 ms `GetAsyncKeyState(VK_ESCAPE)` 轮询会漏掉极短按键（Windows-MCP `Shortcut("esc")` 实测 350 ms 后工具条仍在）。修复：随 enabled 安装 `WH_KEYBOARD_LL`，只认 `WM_KEYDOWN` / `WM_SYSKEYDOWN` 且 `vkCode == VK_ESCAPE`，回调只入队 `Event::SelectionEscape`（不记录其它按键），主线程在工具条/结果窗可见时 `dismiss()`；关闭/禁用时卸载。不要再改回轮询。
- **启用划词后空闲内存升高**：release 隔离实例（2560×1600@150%）空闲壳从 005 的 WS 11.53 / Private 1.71 MB 升至 21.59 / 3.07 MB（启用划词、无面板、`webview2=0`）；工具条显示 21.61 / 3.09，结果卡打开 27.79 / 4.30。归因于 UIAutomation / 低级钩子 / 选区模块加载，不是面板或 WebView2；只做了单次采样，未做长时间泄漏测试，作为观察项记录。
- **系统/浏览器自带选区工具条遮挡**：Windows 11 记事本选区上的 Rewrite 圆形按钮、Edge 的选区 mini toolbar 都可能压住我们的 `FloatLiteSelectionToolbar`（都贴近选区/鼠标）。用 `WindowFromPoint` 命中测试确认点击仍落在 `FloatLiteSelectionToolbar` 即不是我们的窗口失效；不要为此把工具条移离选区上方 8 逻辑 px 的规则。截图证据可改用 Edge 长文本页或移动页面位置避开遮挡。
- **Edge 测试拖选偶尔多开 Bing 搜索标签页**：在 Edge 里点我们的工具条或拖选选区后，可能出现 `… - 搜索` 新标签。控制实验：关闭划词助手（`selection.json` `enabled:false`，不装鼠标/键盘钩子，日志仅 `selection: disabled`）后，用同一 Windows-MCP 拖选同一段文字，Edge 仍新增 Bing 搜索标签（7→8 tabs）；竖排标题选区两个工具条不重叠时不出现。判定为 Edge 对自动化拖选/其自带选区工具栏的行为，不是 006a 代码触发，未按产品缺陷处理；真实用户手选仍待观察。
- **006a 证据截图与 PrintWindow**：`mcp__windows__Screenshot` 的 `save_path` 保存 1728×1080 下采样图（物理 2560×1600 × 0.675），裁剪/复核按预览坐标；`region` 参数是 `[left, top, right, bottom]` 而非宽高；`save_path` 不覆盖已有文件，需用新文件名。`PrintWindow` 对 DPI-unaware / 分层工具条会得到虚拟化尺寸且文字被裁（251×43 只显示了部分文案），不要用作证据；用整屏截图裁剪并先确认裁切区域包含完整内容（曾因裁掉结果卡左侧文字区误判「结果卡空白」）。
- **开关默认与隔离测试**：`selection.json` 缺失/损坏/版本不符按关闭处理；测试用 `scripts/test-launch.ps1 -Keep` 保留开关状态验证重启持久化。临时改测试 `config.json` 做错误路径前备份，`config.json` 无 BOM 写回；凭据管理器密钥不要动。

## 2026-12-19 · 006b VM 验收排障记录（面板输入 / 焦点核对 / 生成中 guard / 进程过滤）

- **Windows-MCP `Type` 在 WebView2 面板输入框失败并带入旧剪贴板**：实测 `Type` 对面板输入框操作后读回旧剪贴板哨兵（`SENTINEL-006B-DO-NOT-TOUCH` 被贴进输入框），文本并没有按预期写入。长文本改用显式 `mcp__windows_vm__Clipboard({mode:"set"})` + `Click` 聚焦输入框 + `Shortcut("ctrl+a")` / `backspace` / `ctrl+v` / `enter`；这是 VM 自动化限制，不是产品缺陷（但测试前务必设置剪贴板哨兵为已知值并区分来源）。
- **记事本拖选已选中文本会拖动文字**：重新拖选前先点记事本空白处清除选区，再执行 `Move({from_loc, loc, drag:true})`；否则会拖动原选区文字、导致选区内容变化。
- **验证追问卡不抢焦点**：在 guest 用 `powershell.exe`（或同一 MCP 会话）取 `GetForegroundWindow` + `GetWindowText` / `GetClassName`，实测打开卡片后仍为 `fg_class=Notepad`、`fg_title=*FloatLite jumps over the lazy dsele - Notepad`；不要只凭截图判断焦点。
- **生成中发送 guard 的验证方式**：VM 上 toast 画面不易截到；用日志联合证明——先让面板流式生成长回复，再从记事本追问并发送，应只出现 `selection: ask dispatched` 而没有 `ipc: Ai(Ask ...)`，原会话继续流式、`history` 目录无新增 ask 会话（另有第三个文件是原会话续写，不是新会话）。日志关键词检索选用选区/问题短串（如 `这句话|请再简短|选中的这段`），确认命中 0。
- **guest 进程与内存过滤**：`Stop-Process` 后 guest 仍可见其他 `msedgewebview2` 进程，属于 Windows Widgets / SearchHost；统计/确认退出时按命令行 `--webview-exe-name=floatlite` 过滤，不能只看进程名。面板首次打开在 VM 约 8 s（release，含子进程启动/WebView2 初始化），后续会快一些。

## 2026-12-21 · 006c VM 验收排障记录（层窗口几何 / 菜单与 EDIT / 启动超时 / 输入与截帧）

- **分层窗口阴影边距导致工具条错位 / 点击无响应**：`FloatLiteSelectionToolbar2` / `FloatLiteSelectionResult2` 的 ULW 位图包含透明阴影边距（`TOOLBAR_SHADOW_MARGIN=(24,54,24,36)`、`RESULT_SHADOW_MARGIN=(40,32,40,52)`，96 DPI 不缩放）。窗口客户区坐标 = 可见 body 坐标 + margin；`UpdateLayeredWindow` 必须用扩展后的外层矩形定位，鼠标命中须用 `hit_button(x-ml, y-mt)` / 布局内 `Layout::hit` 换算。定位或命中少了 margin 会出现内容压字、点按钮无反应。
- **chip / 语言菜单被 footer 输入框遮住或命中被截**：footer 的 EDIT 是独立子窗口，画在分层窗口之上，`draw_menu` 画在分层表面也盖不住它；菜单打开时必须在 `sync_edit` 里 `hide_edit_window()`，关闭后恢复。`Layout::hit` 中菜单项 / 菜单空白必须先于 chip / 语言行检查，否则与语言行重叠的菜单项会命中 `Lang` 而打不开 / 选不中。
- **标题被省略号截断**：结果卡 header 的标题绘制宽度原先按估算宽精确相等，中文两字即变「翻…」；`compute_layout` 给标题 natural 宽留余量（+16）。
- **VM 升级 WebView2 152 → 159 后面板稳定 10 s 启动超时**：Windows Update 期间及其后 `--panel` 冷启动 `child initialized` 7.7–19 s（shell 拉起可达 15–17 s），原 `STARTUP_TIMEOUT=10 s` 会把已加载到 9.8 s 的面板判失败。设 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` 指旧版或 `WEBVIEW2_USER_DATA_FOLDER` 指新目录仍慢，排除 profile 损坏；`Add-MpPreference -ExclusionPath C:\FloatLiteTest` 只偶有改善。已放宽为 30 s（D030）；不要只因单次慢启动再改更短。
- **失败兜底态下追问 / 去配置静默丢失**：面板启动超时或 child 退出后 `fail_open` 保留 `open=true`、`host=None`；原先 `open_panel` 开头 `if self.open { return; }` 挡住重开，`begin_ask` / `open_config_panel` 无 host 便直接返回，卡片关闭却无面板 / 无日志。修复见 D030（`open && host.is_none()` 时重建子进程）。复现：杀掉 panel child 或让启动超时，再触发底部追问。
- **`SendKeys` 直接键入 WebView2 输入框无效**：guest PowerShell 的 `[System.Windows.Forms.SendKeys]::SendWait("text")` 对 WebView2 composer 不生效（placeholder 仍在）；改为点击输入框 → `Set-Clipboard` → `SendWait("^v")` → `SendWait("{ENTER}")` 成功。原生 footer EDIT 子窗口可直接用 `SendKeys` 粘贴 / 回车（需先点击聚焦）。
- **记事本拖选**：新版记事本的 Windows-MCP `Move({drag:true})` 拖选无效（状态栏仍行1列1）；guest 用 `SetCursorPos` + `mouse_event(2/4)` 拖选可靠，终点必须落在文本区（多行长文要落在文本区中间，如 y=1100）。双击选词用两次 `mouse_event(2/4)` 短间隔。
- **Loading / 流式截帧**：真实模型 1–2 s 返回，300 ms 间隔的 `CopyFromScreen` 连续截帧通常只抓到流式末帧或完成帧；用主机慢 SSE mock（`/slow/` 10 s 后发片、`/stream/` 0.6 s 后 40 片 × 0.45 s）配日志 `headers_ms` / `first_content_ms` 验证骨架、「正在思考… 已用时 Ns」、≥8 s 脚注和停止。`CopyFromScreen` 存本地再 `Invoke-WebRequest -Method Post -InFile` 上传不会阻塞 UI 线程，但 Python 上传请求本身有延迟，需单独处理。
- **VM 慢机时 WU 占 CPU**：`TiWorker.exe` 安装累积更新时持续占单核、WebView2 初始化等 IO/CPU 更慢；验收面板启动前先看 guest CPU / TiWorker 是否结束，不要把这个波动当产品回归。

## 2026-12-21 · 006d VM 有声验收排障记录（HDAudio / OneCore / vmctl / 资源过滤）

- **VM 无声 / 声音枚举为空**：VMX 原未带声卡。经用户 2026-12-21 批准，关机备份 `Win11-FloatLite.vmx.bak-20261221-audio` 后写入 `sound.present = "TRUE"`、`virtualDev = "hdaudio"`、`autodetect = "TRUE"`，重启 guest 后 SAPI 能枚举并实际发声。改 VMX 属不可逆宿主配置，改前必须关机、备份并经用户确认。
- **声音枚举只有桌面 SAPI、漏掉 Win11 OneCore 声音**：`SPCAT_VOICES`（`HKLM\SOFTWARE\Microsoft\Speech\Voices`）只列桌面声音；本机 Huihui/Zira 在桌面，Kangkang/Yaoyao 在 `HKLM\SOFTWARE\Microsoft\Speech_OneCore\Voices`。需分别 `ISpObjectTokenCategory::SetId` + `EnumTokens` 读取 `Attributes\Name` / `Attributes\Language`，逐个用 `SpVoice::SetVoice` 验证，失败的跳过，按去 ` Desktop` 后缀的名称 + 语言去重；否则菜单少声或重名。
- **SAPI COM 必须 STA 且按需释放**：`app.rs` 主线程已有 `CoInitializeEx(None, COINIT_APARTMENTTHREADED)`，`SpVoice` 在控制器 tick / 点击的主线程上创建与使用；`Speak` 用 `SPF_ASYNC | SPF_IS_NOT_XML`，停止用空串 + `SPF_PURGEBEFORESPEAK` 清队列后释放；完成判定 `GetStatus` 的 `dwRunningState & SPRS_DONE`。不要为此起线程/子进程或常驻 COM 对象；实测读完/停止后无残留发声，内存恢复。
- **主机 WLAN 地址漂移导致 `vmctl` 不可达 / guest 失联**：主机 WLAN 从 `192.168.196.103` 变为 `10.169.146.124`（更早为 `192.168.196.220` 网段），guest 仍静态 `192.168.196.220/24`，`vmctl health` 超时。主机非管理员不能给 WLAN 加别名 IP；改用 VNC（`rfb.py` 走 `127.0.0.1:5901`，需 DSH bundled Python 才有 PIL）操作 guest，上传脚本并恢复 guest 端配置。
- **vmctl 内联 PowerShell 的 `$_` 被转义吞掉**：通过 vmctl 传 `Where-Object { $_.ProcessName -eq ... }` 会变成 `.ProcessName` 导致报错；复杂命令一律写本地 `.ps1` 后 `vmctl put` 上传再执行。guest 交互可用 `vmclick.ps1` / `vmdrag.ps1` / `vmright.ps1`（`SetProcessDPIAware` + `SetCursorPos` + `mouse_event`），比 Windows-MCP 点击更稳。
- **guest 上的 msedgewebview2 不一定属于 FloatLite**：`Get-Process msedgewebview2` 会看到系统 Widgets / SearchHost 的进程；以 `scripts/mem.ps1` 的进程树计数或命令行 `--webview-exe-name=floatlite` 过滤为准，不要误报面板残留。
- **朗读隐私与资源验收**：全量日志只应出现 `tts: start/done/stop voice=... mode=... duration_ms=...`；验收时对日志检索选区 / 结果关键词应 0 命中，同时核对 history 目录无新增、剪贴板哨兵不变。`mem.ps1` 在空闲 / 朗读中 / 停止后各测一次，并确认无常驻 SAPI 进程；本片实测空闲 11.79/1.96 → 朗读中 36.15/7.28 → 停止后 26.64/6.18 MB。
- **无系统声音（空列表）无法在 VM 自然构造**：不要为验收卸载宿主声音驱动；用 `choose_voice` / `empty_text_does_not_start_speech` / `speech_result_notice_covers_fallback_and_failures` 单测与空列表 UI 代码路径覆盖，并在 SPEC 验收记录中注明。
- **声音菜单是独立无焦点层窗口**：`FloatLiteSelectionVoiceMenu` 要纳入 `SelectionUi::contains_point`；锚点按工具条/结果卡位置夹紧工作区；点外部 / Esc / 选区变化 / 新动作都要收起；词典喇叭只有 `Layout::hit` 在裁剪后的 body 区域内才命中。

## 2026-12-22 · 007a VM 面板驱动排障记录（冷启动 / 坐标 / 二进制哈希）

- **WebView2 面板冷启动 8～17 s：不要在固定 sleep 后直接点击 / 粘贴**：面板先显示原生快窗「正在唤醒面板」，此时点击落在快窗或未就绪页面上，脚本看似成功但问题从未发出（截图一直是空态）。驱动应轮询 guest `floatlite.log` 的 `panel: shown`（或窗口标题 / 截图状态）再输入；本次 4 个场景均约 7.5～8.8 s 才开始显示。
- **截图预览的 12px 边距与坐标**：444×624 预览由 420×600 窗口加 12px 边距组成；按预览直接估点击点会偏。先按像素定位（本次芯片 y=352 → 窗口 y=340，窗口坐标 = 预览坐标 − 12）；「清除」芯片在已有上限时显示、隐藏后芯片组右对齐会整体右移约 36px，切状态后要重新定位。
- **guest 上的旧 exe 可能同字节数但不同哈希**：`C:\FLTest\007a\floatlite.exe` 与主机新 `target\release\floatlite.exe` 同为 2,201,088 字节，但 SHA-256 不同，导致新行为 / 新配置 UI 缺失。验收前用 `Get-FileHash` 对比主机与 guest，确认一致再跑；重新上传后配置与 usage 回退才通过。

## 2026-12-22 · 007b 前置：搜索源实测与 VM 网络修复

### 主机 vs guest 的结论差异（重要）

**同一批搜索源，主机与 guest 的可达性完全不同**，不能用主机探测代替 VM 实测（D027）：

| 源 | 主机（`10.169.146.124`，走 WorkBuddy 代理） | guest（VM，VMnet1 → 主机 `vm-proxy.py`） |
|---|---|---|
| `www.bing.com/search?mkt=zh-CN` | 200 / 111 KB / 10 个 `b_algo` | 200 / 104 KB / **10 个 `b_algo`**（1378 ms，最终落 `cn.bing.com`） |
| `search.seznam.cz` | **000 不可达** | **200 / 229 KB**（6990 ms） |
| `search.naver.com` | **000 不可达** | **200 / 1.25 MB**（9361 ms） |
| `api.github.com` | 未测 | 200 / 18.9 KB，JSON 正常 |
| `api.stackexchange.com` | 未测 | 200 / 21.9 KB，`quota_max=300` |
| `www.so.com` | 302 → `qcaptcha` | 200 → **`qcaptcha`（6468 B，验证码墙）** |
| `www.baidu.com` | 302 | 200 → **`bioc-static.cdn.bcebos.com/pages/ds_svcp.html`（安全验证墙）** |
| `www.sogou.com` | 302 | 200 → **`/captcha/?antip=web_sh2`（验证码墙）** |
| Mojeek | 403 | 403 |
| DuckDuckGo html / lite | 000 | 超时（15 s） |
| Yahoo / Wikipedia / Google News | 000 | 502 / 502 / 超时 |
| `api.mwmbl.org` | 未测 | 422 |

**教训**：主机上「只有 cn.bing 可用」的结论是**代理环境造成的假象**。guest 上 seznam / naver / GitHub API / StackExchange API 都可用。选源必须在 guest 实测。

### Bing 解析已按插件做法验证可行

`dsh-union-search` 的 `src/engines/free/bing.ts` 用 `https://www.bing.com/search?q=..&mkt=zh-CN` + `USER_AGENT`（Chrome/126）+ `Accept-Language: zh-CN,zh;q=0.9,en;q=0.8`，正则 `<li class="b_algo"[\s\S]*?</li>` 抽 url/h2/p。该做法在主机与 guest **均逐字复现成功**（10 条，含标题/URL/摘要）。

插件源码里的其他关键事实（`src/engines/common.ts` / `free/*.ts`）：
- `www.bing.com` 会 302 到 `cn.bing.com`，同一 UA **偶发返回 0 字节（约 1/5）** → 必须带重试（插件 `fetchHtmlWithRetry`：3 次、间隔 1.5 s、`len > 500` 才算成功）。
- **Bing 不支持翻页**（插件 2026-12-05 四组实测：`count` / `first` / `FPIG` / RSS 全部无效），`maxResults` 超过 10 只能给 10 条。
- Bing 无结果时会返回**只匹配首个 token 的无关缓存页**（`b_algo` 仍是 10 条），插件抛 `low-relevance` 而非当作空结果 —— 不做相关性守卫会把降级误判成解析失败。
- 360 的真链在 `data-mdurl`，`a[href]` 是 `so.com/link?m=…` 跳转壳；结果容器是 `<li class="res-list">`。**但本机与 guest 均已撞验证码墙**。
- 插件把 `so360` / `baidu` / `sogou` 等国产档列入 `NEVER_PROXY_ENGINES` 强制直连；`ddg` / `yahoo` / `naver` / `seznam` / `wikipedia` 等外网档默认 `proxy`。**本机 guest 实测与该表一致**（国产档撞墙、外网档经代理可达）。

### VM 网络修复（本次踩坑）

- **主机 WLAN IP 再次变化**：`192.168.196.103` → `10.169.146.124`（网关 `10.169.0.1`）。guest 的 `192.168.196.220` 与 `10.169.167.73` 从主机都 ping 不通，但 **guest 新增了 `169.254.156.220`（VMnet1 段）**，`vmctl.ps1` 已指向它，通道正常（`health` 约 60 ms）。
- **guest 访问主机代理要走 VMnet1 地址**：guest 代理必须设 `169.254.156.119:8888`（主机 VMnet1 IP），不是主机 WLAN IP `10.169.146.124:8888`——后者从 guest 不通（`curl -x` 返回 000，代理端零连接日志）。
- **`vm-proxy.py` 白名单要加 `169.254.156.220`**：原白名单只有 `10.169.167.73` / `192.168.196.220`，guest 新地址不在其中会被静默丢包（表现为全部 15 s 超时，与「源不可达」无法区分）。
- **VNC 只能看不能执行命令**：`rfb.py` 走 `127.0.0.1:5901` 可截屏（2258×1360），但用 VNC 逐字符往 PowerShell 打字会被 **PSReadLine 预测/补全打散**（实测 `Set-PSReadLineOption` 变 `set-psreadlineoption-prediction source`、`InterfaceAlias` 变 `nterface alas`、`$PSStyle` 变 `p$style`），`Win+R` 也会被已开窗口吃掉。要执行命令一律走 `vmctl.ps1`（agent HTTP `8111`），不要用 VNC 打字。
- `vmrun -gu tester -gp tester runProgramInGuest` 报 `Invalid user name or password`，guest 凭据不在手边；**`vmctl.ps1` + `agent-token.txt` 是当前唯一可靠通道**。

## 2026-12-23 · 007b 搜索返修（BotWall 误报 / 整句检索 / 重试命令）

- **正常结果被误判成验证码墙**：旧 `fetch_once` 在解析前对整份响应体检查 `captcha` / 验证码等关键词；RSS 某条正常结果的 `<description>` 提到这类词，整次检索就报 `BotWall`，随后 HTML 回退又因 `LowRelevance` 失败，看起来像「搜索完全不可用」。修法：先解析，只有解析不出结果时才用 `classify_parse_failure` 判墙（`parse_bing_rss_checked` / `parse_bing_html_checked`）。
- **用户问题句直接进 SERP**：「你试一下联网搜索，能正常联网搜索吗」「…GPT最近新出的电脑控制工具是什么」原样传给 Bing，结果不相关。修法：`search::prepare_query` 去请求前缀、疑问尾词，并丢弃「搜索本身能不能用」的元问题子句；`is_retry_command` 识别「重试 / 再搜一次 / 重新联网搜索」等命令，由 `search_query_for_messages` 复用上一条清洗后的检索词。
- **「重试」不是检索词**：旧逻辑把「重试联网搜索」搜成「重试」，返回 Java / 微服务的重试机制文章；现在重试命令只复用上一轮 query，不会拿控制词去搜。
- **Bing 对部分中文 GPT 问句只给通用页**：`GPT最近新出的电脑控制工具` / `OpenAI 电脑控制工具` 在 zh-CN 下返回 ChatGPT 登录页、GPT 中文站等；`OpenAI Computer Use` / `Skydive OpenAI` 可命中 Computer Use / Skydive。`is_low_relevance` 对单 token 查询放行，因此通用页可能被视为成功，模型会自行判断「资料不足」；需要准确答案时让用户补英文关键词/产品名，或后续单独做查询改写/翻译（不在当前片）。
- **主机 150% 缩放 + WebView2 自动化**：FloatLite 面板的 WebView2 不暴露 UIA/DOM，`Click` 按截图像素换算的坐标可能点不中输入框；实测先用热键开合一次让输入框拿焦点，再 `Clipboard` 写文本 + `Ctrl+V` + `Enter` 可稳定发送。

## 2026-12-23 · 008 对话视觉（host 实测坑）

- **`CONTROL_PREEMPTED: ready`**：Windows MCP 的桌面控制可能因用户接管或开合面板被抢占；先查 `ControlStatus`，不要连续重试点按。证据图改用完整桌面截图 + Pillow 按面板区域裁剪更稳。
- **host / guest WebView2 内存不可直接比**：host 面板 8 进程 WS 500.33 / Private 247.05 MB，guest 006c 基线 323.24 / 94.55 MB（版本/系统不同）；验收看同一隔离条件（`--panel-idle-seconds 2`）下面板关闭 5s 后回落 1 进程、`webview2=0`。
- **操作行 hover 隐藏的键盘回退**：`opacity: 0; pointer-events: none` 不影响 Tab 聚焦；`:focus-within` 负责显示。改这段 CSS 后要用 `Shift+Tab` 验证，并保留 `@media (hover: none)` 常显。

## 2026-12-23 · 010 划词工具条收起 / 结果卡固定

- **`SelectionCheck` 过期结果必须复位 `verify_inflight`**：UIA 核对 worker 返回时若 `seq` 已不是当前 `capture_seq`，会被直接丢弃；此时若不把 `verify_inflight` 复位为 `false`，400ms 核对会永久卡住，之后在「同一目标窗口内删除/折叠选区」时工具条不再自动收起。现有防护：新划词 / 关闭 / `cancel_pending_capture` / `SetContext` 都置 `false`；新增丢弃路径时必须同样复位。
- **UIA 选区核对只在同一目标窗口前台进行**：80ms tick 比较 `GetForegroundWindow` 与选区建立时目标窗口；工具条/结果卡/声音菜单/追问输入等本进程 UI 窗口获焦时先不判定，否则点卡内按钮会把工具条误收。UIA 取不到焦点/无 `TextPattern` 视为未知（`None`）不收起，避免误伤。比较前要 trim 并规整 CRLF，否则带换行的多行选区会被误判为「已变化」。
- **VM 断网时的验收方式**：guest 访问不到真实模型接口时，请求约 10s 后进入「翻译失败 / 请求超时」卡；可用加载态与失败态验收固定/外部点击/关闭/替换，但「固定后在流式生成中保留」只能由单测 `pin_toggle_keeps_streaming_and_card_content` 覆盖，不要写成 VM 已实测。

## 2026-12-23 · 011 搜索智能化（VM mock 验收坑）

- **VM mock 被系统代理截走**：guest 的 WinHTTP / WinINet 代理指向主机 `169.254.156.119:8888`，app 的 `WinHttpOpen` 用 `WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY`，搜索 `www.bing.com` 会被代理接管，本地 mock 443 收不到连接（表现为连接挂起 / 超时）。验收前需临时 `netsh winhttp reset proxy` 与 HKCU `Internet Settings\ProxyEnable=0`，收尾恢复原值（原 WinHTTP bypass `169.254.156.119;169.254.156.220;localhost;127.0.0.1`；WinINet ProxyEnable=1 / ProxyServer=169.254.156.119:8888 / 原 ProxyOverride 保留）。
- **mock Bing RSS 正文小于 500 字节会被当成空响应**：`search.rs` `fetch_once` 对 `body.len() < MIN_BODY_BYTES(500)` 返回 `Transient reason=empty body`；中文 1–2 条 RSS 很容易不足 500 B，导致 2 provider × 3 次重试后静默失败。mock 里加一段 XML 注释 filler（≥700 B）即可；真实 Bing 正常响应远大于该阈值。
- **mock 503 的失败路径约 28 秒**：2 个规划查询 × Bing RSS/HTML 两 provider × 3 次尝试 × 1.5 s 退避，别在 5–10 秒就判定「卡死」；等状态行变「检索失败，已按已有知识回答」再取证据。
- **Shift+点击在 VM 自动化里不生效**：mcp Click 不携带 Shift 修饰键，会重复触发 `OpenUrl`；用 guest 端 P/Invoke `keybd_event(VK_LSHIFT)` + `SetCursorPos` + `mouse_event` 在同一个脚本/桌面里完成按下、点击、抬起，才能验证复制 URL 且不打开浏览器。
- **含 `sources` 的新会话不能被旧版本读取**：`history.rs` 对 assistant 消息只允许已知键，旧二进制遇到 `sources` 会拒绝加载；不要拿旧 release 直接读新数据目录。返回旧版本验收时先备份并清空测试数据目录。
- **mcp Screenshot 偶有延迟/错位**：VM 验收证据统一用 `vmctl.ps1 shot -Local <host path>` 取完整桌面，再用显示坐标 × 物理/显示比例换算点击点（本 VM 2258×1360，面板 420×600 位于 x 1738..2158）。

## 2026-12-24 · 012 免 key 搜索通道与状态行（实测坑）

- **匿名免 key 端点会 429 / 限流 / 变更**：Tavily keyless 在 2026-12-24 宿主机 curl 先 429 重试后 200；Keenable 公开池按 IP 限流。四个新通道均须保留「失败回退下一通道 + 30 s 总预算」，不能因首选失败阻断回答；日志只记 provider/条数/耗时/状态，不记查询与结果正文。
- **中文相关性守卫别按单词切**：新通道若沿用 Bing 的词级规则会误杀合理改写；改为全部结果与查询 token 零命中才判低相关，中文用 bigram，并用真实中文查询集校准（本片 6 条固定查询全部首选相关）。
- **任务词要两端清洗**：只改规划提示词，模型仍可能输出「简要 / 详细」；本地 `strip_task_words` 必须在 `prepare_query` 末尾与 `parse_plan_response` 每个候选上统一执行，清洗后为空的候选直接丢弃，否则会用纯任务词去搜。
- **VM 悬浮球点击坐标**：2258×1360 的测试 VM 上实际为 [2200,1255]；旧坐标 [2218,1288] 落在球外，表现为点了没反应。证据截图统一用 `vmctl.ps1 shot -Local`，`mcp Screenshot` 偶有延迟/缩放。

## 2026-12-24 · 012b 对话排版与界面清理（VM 验收坑）

- **`vmctl.ps1 shot` 偶发卡住/超时（约 120 s）并拖累 Windows-MCP connect timeout**：本片两次遇到，表现为命令长时间无返回，随后 MCP 工具短暂连接失败；改用 `mcp__windows_vm__Screenshot` 取图，再把返回的 host 附件复制到 `docs/shots/`。它与 012 的「统一用 vmctl shot」记录并不矛盾：两种方式都备用，vmctl 卡住时切换，不要并发重复调用。
- **`mcp__windows_vm__Type` 对 WebView2 输入框仍不可靠**：报 `The typed text did not arrive: field reads back ''`；改用 guest PowerShell `Set-Clipboard -Value '...'` + 点击输入框 + `Ctrl+V` + 点击发送按钮。
- **`vmctl.ps1` 文件传输参数**：上传 `put <host local> -Remote <guest path>`；取回 `get <guest path> -Local <host path>`。
- **012b 实测坐标（VM 2258×1360）**：面板右上新建/历史/AI 配置/关闭约为 (2035,717)/(2065,717)/(2093,717)/(2132,717)；composer 输入框约 (1900,1216)，发送约 (2112,1233)；悬浮球约 (2205,1258)，右键菜单“退出”约 (2140,1240)；`mcp Screenshot` 预览 1693×1020 到物理坐标乘 1.3333。

## 2026-12-24 · 013a 工具调用与多源搜索（VM 验收确认）

- **Firecrawl / Exa 瞬时失败不阻断**：本轮 VM 真实检索中 Firecrawl 出现 `Transient reason=http status`、Exa 一次返回 0 items，三槽并发（keenable/tavily、firecrawl/exa、bing-rss/bing-html）由补位槽完成，日志只记通道/命中数/耗时/状态/原因。
- **`mcp__windows_vm__Type` 对 WebView 输入框可用，但需读回确认**：本次两轮均成功读回并 Enter 发送；与 012b 的失败记录并存，失败时仍退回 guest `Set-Clipboard` + `Ctrl+V`。
- **VM 悬浮球点击仍以 (2200,1255) 为准**：2258×1360 下点 (2182,1283) 不会打开面板；全局热键 `Ctrl+Shift+Space` 可直接打开。
- **内存统计要按 CommandLine 过滤**：guest 上 `msedgewebview2.exe` 可能混入 Windows SearchHost 的 WebView2 进程，按 CommandLine 含 `FloatLite` 过滤才是本应用；两个抽样：面板打开且两轮后主壳 7.1 MB + `--panel` 3.3 MB + 6 个 webview，面板 suspended 后主壳 6.5 MB + `--panel` 0.8 MB + 6 个 webview（合计约 7.4 MB，低 WorkingSet 口径）。
- **日志隐私核对方法**：`Get-Content "$env:LOCALAPPDATA\FloatLite\logs\floatlite.log"` 直接查 `search:` 行，应只有 provider/hits/ms/status/reason/round 与 worker 汇总，不含用户问题、检索词、URL、正文。
