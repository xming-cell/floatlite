# DEV · 本地开发模式速查

> 给自己用的操作手册；所有命令都在仓库根目录 `D:\MyFiles\projects\floatlite` 下执行。
> 需要：Windows 10/11、Node + pnpm、Rust（`cargo` 在 `%USERPROFILE%\.cargo\bin`）、WebView2 Runtime。
> 规则提醒：常驻壳只允许 Rust + Win32；dev 模式只有 debug 构建支持，release 会拒绝 `--dev-url`。

## 0. 首次准备（每台机器一次）

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend build   # build.rs / include_str! 要求 frontend/dist/index.html 存在，dev 模式也躲不开
```

启动前确认托盘里没有旧的 FloatLite（右键 → 退出 FloatLite），否则会多一个悬浮球，全局热键也可能冲突。

## 1. 启动 dev 模式（两个终端）

**终端 A：Vite 开发服务器**

```powershell
pnpm --dir frontend dev
# 看到 Local: http://127.0.0.1:5173/ 即成功；5173 被占用会直接退出（strictPort）
```

**终端 B：debug 壳加载 dev URL**

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo run -- --dev-url http://127.0.0.1:5173/
```

打开面板：按 `Ctrl+Shift+Space` 或左键点悬浮球。

## 2. 实时查看效果

| 想看什么 | 怎么做 |
|---|---|
| 壳内实时改样式 | 改 `frontend/src/App.vue` 等并保存；Vite HMR 约 1–2 秒后自动刷新面板，不用重启 exe |
| 只看界面（不测 IPC） | 浏览器打开 `http://127.0.0.1:5173/`；没有 `window.ipc`，点“测试 Rust 桥接”显示“当前环境没有 IPC 通道”是正常的 |
| 看 DOM/Console/Network | 启动改成 `cargo run -- --dev-url http://127.0.0.1:5173/ --devtools`，打开面板时会弹出 DevTools 窗口；Console 里 `window.ipc` 应存在 |
| 设计静态稿（002 产出后） | Vite 运行时打开 `http://127.0.0.1:5173/design/<文件名>.html`；纯静态页面，不需要壳，也无需 IPC |

验证桥接：面板里点“测试 Rust 桥接”，界面显示“Rust 桥接正常（JS → Rust → JS）”，并且日志出现 `ipc: Ping`。

## 3. 看日志

默认日志文件：`%LOCALAPPDATA%\FloatLite\logs\floatlite.log`（当前用户）。

```powershell
# 实时跟踪
Get-Content "$env:LOCALAPPDATA\FloatLite\logs\floatlite.log" -Wait -Tail 10 -Encoding UTF8
```

正常顺序大致是：

```text
shell: log file ...
windows ready (tray=true, hotkey=true)
panel: creating window (...)
loading dev url http://127.0.0.1:5173/
webview ready in ... ms
shown in ... ms
ipc: Ping
```

想写到仓库里的临时文件（不要提交）：

```powershell
cargo run -- --dev-url http://127.0.0.1:5173/ --log-file .\dev.log
# 另一终端：Get-Content .\dev.log -Wait -Tail 10 -Encoding UTF8
```

## 4. 停止与清理

- 关面板：面板 X / `Esc` / 再按一次热键；面板关掉后壳仍在托盘。
- 退程序：托盘图标右键 → “退出 FloatLite”；或结束 `cargo run`（终端 B `Ctrl+C`）。
- 停 Vite：终端 A `Ctrl+C`。
- 确认无残留：

```powershell
Get-Process floatlite -ErrorAction SilentlyContinue
```

（正常应无输出；面板打开期间有 `msedgewebview2` 子进程，关面板/退程序后应消失。）

## 5. 常见问题

- **`--dev-url` 被拒绝 / 打开错误框**：用了 release exe。dev 模式必须 `cargo run`（debug）。
- **Vite 启动即退出**：5173 被占用（`strictPort: true`）；关掉占用进程，或改 `frontend/vite.config.ts` 的端口（同时改 `--dev-url`）。
- **cargo 编译报 `frontend/dist/index.html` 不存在**：先 `pnpm --dir frontend build`，dev 模式也一样。
- **改代码面板没变化**：确认改的是 `frontend/src/` 下文件，Vite 终端有 HMR 输出；确认终端 B 用的是 debug 壳 + dev URL。
- **页面空白 / 连接失败**：Vite 终端 A 是否还在运行？面板关掉重开；检查 `http://127.0.0.1:5173/` 能否在浏览器打开。
- **热键没反应**：壳里是否已注册热键（日志 `windows ready (tray=true, hotkey=true)`）；是否有另一个 FloatLite 在跑。
- **日志看不到**：检查 `$env:LOCALAPPDATA` 路径；或启动时加 `--log-file` 指定路径。
- **测试桥接按钮显示“当前环境没有 IPC 通道”**：在纯浏览器里打开时是预期行为；必须用壳的 WebView2。

