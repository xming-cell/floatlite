# TROUBLESHOOTING

> 每踩一个新坑，在这里记一条：现象 → 原因 → 修复 → 如何避免回退。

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
- 注意：`EmptyWorkingSet` 需要 `PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA`（0x500）权限才生效（用进程外工具做同样的操作时注意权限）。私有提交的 36 MB 是 002 的待评估项。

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
- 这是已知缺口，不是故障：记录在 `SPEC.md` 风险与 `LOG.md` 遗留，输入到 002（WebView2 启动参数、独立 panel host 进程、加载占位等）。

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