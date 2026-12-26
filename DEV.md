# DEV · 本地开发模式速查

> 给自己用的操作手册；所有命令都在仓库根目录 `D:\MyFiles\projects\floatlite` 下执行。
> 需要：Windows 10/11、Node + pnpm、Rust（`cargo` 在 `%USERPROFILE%\.cargo\bin`）、WebView2 Runtime。
> 规则提醒：常驻壳只允许 Rust + Win32；dev 模式只有 debug 构建支持，release 会拒绝 `--dev-url`。003 起 WebView2 在壳拉起的 `--panel` 子进程里运行，`--dev-url` / `--devtools` 会由壳透传给子进程。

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
| 实时改样式 | 改 `frontend/src/App.vue` 等并保存；Vite HMR 约 1–2 秒后自动刷新面板子进程里的页面，不用重启 exe |
| 只看界面（不测 IPC） | 浏览器打开 `http://127.0.0.1:5173/`；没有 `window.ipc`，点“测试 Rust 桥接”显示“当前环境没有 IPC 通道”是正常的 |
| 看 DOM/Console/Network | 启动改成 `cargo run -- --dev-url http://127.0.0.1:5173/ --devtools`，打开面板时由面板子进程弹出 DevTools 窗口；Console 里 `window.ipc` 应存在 |
| 设计静态稿（002 产出后） | Vite 运行时打开 `http://127.0.0.1:5173/design/<文件名>.html`；纯静态页面，不需要壳，也无需 IPC |

验证桥接：面板里点“测试 Rust 桥接”，界面显示“Rust 桥接正常（JS → Rust → JS）”，并且日志出现 `ipc: Ping`。

## 3. 看日志

默认日志文件：`%LOCALAPPDATA%\FloatLite\logs\floatlite.log`（当前用户）。

```powershell
# 实时跟踪
Get-Content "$env:LOCALAPPDATA\FloatLite\logs\floatlite.log" -Wait -Tail 10 -Encoding UTF8
```

正常顺序大致是（壳与 `--panel` 子进程共用日志文件，用 `shell:` / `panel:` 前缀区分）：

```text
shell: log file ...
shell: ime disabled in shell, ok=true
shell: windows ready (tray=true, hotkey=true, timer=true)
hotkey: Ctrl+Shift+Space
panel: open begin rect=(...) dpi=...
panel: child spawned pid=...
panel: child initialized in ... ms
panel: prepare 630x900 at ...,... dpi=...
panel: page load started http://127.0.0.1:5173/
panel: page load finished http://127.0.0.1:5173/
panel: webview ready in ... ms
panel: child ready
panel: shown in ... ms
panel: shown
ipc: Ping
```

想写到仓库里的临时文件（不要提交）：

```powershell
cargo run -- --dev-url http://127.0.0.1:5173/ --log-file .\dev.log
# 另一终端：Get-Content .\dev.log -Wait -Tail 10 -Encoding UTF8
```

## 4. 停止与清理

- 关面板：面板 X / `Esc` / 再按一次热键；面板关掉后壳仍在托盘。003 起面板子进程先隐藏并挂起保活，默认空闲 180 s（`--panel-idle-seconds` 可调）后彻底销毁；期间热重开直接复用，超时后重新拉起。
- 退程序：托盘图标右键 → “退出 FloatLite”；或结束 `cargo run`（终端 B `Ctrl+C`）。
- 停 Vite：终端 A `Ctrl+C`。
- 确认无残留：

```powershell
Get-Process floatlite -ErrorAction SilentlyContinue
```

（正常应无输出；面板打开期间有 `floatlite` 壳 + `--panel` 子进程 + `msedgewebview2`，退程序或空闲超时销毁后应全部消失；只关面板时子进程会挂起保活到超时。）

## 5. 常见问题

- **`--dev-url` 被拒绝 / 打开错误框**：用了 release exe。dev 模式必须 `cargo run`（debug）。
- **Vite 启动即退出**：5173 被占用（`strictPort: true`）；关掉占用进程，或改 `frontend/vite.config.ts` 的端口（同时改 `--dev-url`）。
- **cargo 编译报 `frontend/dist/index.html` 不存在**：先 `pnpm --dir frontend build`，dev 模式也一样。
- **改代码面板没变化**：确认改的是 `frontend/src/` 下文件，Vite 终端有 HMR 输出；确认终端 B 用的是 debug 壳 + dev URL。
- **页面空白 / 连接失败**：Vite 终端 A 是否还在运行？面板关掉重开；检查 `http://127.0.0.1:5173/` 能否在浏览器打开。
- **热键没反应**：壳里是否已注册热键（日志 `windows ready (tray=true, hotkey=true)`）；是否有另一个 FloatLite 在跑。
- **日志看不到**：检查 `$env:LOCALAPPDATA` 路径；或启动时加 `--log-file` 指定路径。
- **测试桥接按钮显示“当前环境没有 IPC 通道”**：在纯浏览器里打开时是预期行为；必须用壳的 WebView2。
- **快窗一直停在“正在唤醒面板”或变成失败态**：检查 `panel:` 日志。子进程 `webview ready` 超过 30 s 未就绪会按启动超时进入 QW-3 失败态（2026-12-21 D030：原为 10 s）；可点“重试”或“查看日志”，或检查 WebView2 Runtime / `--dev-url` 地址是否可访问。
- **关掉面板后 `floatlite --panel` 进程还在**：这是隐藏挂起保活，默认 180 s 空闲后才销毁；想快速验证销毁可加 `--panel-idle-seconds 2`。

## 6. AI 验收测试：真实配置 + 隔离数据目录（D025）

AI 测试主流程直接使用真实 AI 配置，不再备份 / 替换 / 恢复 `config.json`，也不为正常流程起 mock。用脚本以隔离的数据目录启动 release 实例，测试产生的历史、日志、面板状态都落在临时目录，不碰真实历史与日志：

```powershell
# 先退出正在运行的 FloatLite（单实例互斥；dev 模式也需先停）
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\test-launch.ps1                       # 默认：%TEMP%\FloatLite-test\FloatLite，每次清空
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\test-launch.ps1 -Keep                # 保留上次测试数据
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\test-launch.ps1 -ExtraArgs "--panel-idle-seconds 2"
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\test-launch.ps1 -NoLaunch            # 只准备测试目录，不启动
```

- 原理：复制真实 `%LOCALAPPDATA%\FloatLite\config.json`（不含密钥）到 `%TEMP%\FloatLite-test\FloatLite`，只对本次启动的进程把 `LOCALAPPDATA` 指向 `%TEMP%\FloatLite-test`；密钥仍由应用从 Windows 凭据管理器读取。
- 测试日志在 `%TEMP%\FloatLite-test\FloatLite\logs\floatlite.log`，测试历史在 `%TEMP%\FloatLite-test\FloatLite\history`。
- 真实接口会消耗额度且回复不确定，断言不要依赖具体回复文本。
- 不要在测试界面保存新密钥：Windows 凭据管理器条目 `FloatLite/AI-API-Key` 全局唯一，会覆盖真实密钥。
- mock 仍用于异常路径（401 / 超时 / SSE 解析 / 上下文超长等）与单元测试；主流程（发送、流式、停止、重新生成、图片、历史）直接用真实配置。

## 7. 默认真机 / 交互测试环境：Windows 11 虚拟机（D027）

除非用户明确要求在主机测试，默认在虚拟机做真机 / 交互 / 发布验收。虚拟机位置、网络与桥接如下（2026-12-22 改为 host-only VMnet1）：

- **虚拟机**：`D:\VMs\Win11-FloatLite\Win11-FloatLite.vmx`（VMware Workstation；`Win11-FloatLite`，4 GB / 4 vCPU，host-only VMnet1，不是 bridged）。guest：Win11 专业版，`WIN11-FLT\tester`（管理员），当前主用地址 `169.254.156.220/16`（VMnet1 自动地址，可能漂移；历史地址 `192.168.196.220`、`10.169.167.73` 从主机不再可达），屏幕 2258×1360 / 96 DPI。主机侧 VMnet1 地址当前为 `169.254.156.119/16`；主机 WLAN 当前为 `10.169.146.124`，但 guest 不走 WLAN。
- **连通性检查**：先在主机用 `D:\VMs\Win11-FloatLite\vmctl.ps1 health` 或 `Test-NetConnection 169.254.156.220 -Port 8111` 确认 guest 地址；地址变了就同步改 `vmctl.ps1`、DSH `cordis.patch.yml` 的 `windows-vm-mcp` URL、guest 防火墙放行源（主机 VMnet1 IP）与 `vm-proxy.py` 的 `ALLOWED`。
- **桥接**：guest 计划任务 `FloatLite-WindowsMCP` 启动 Windows-MCP HTTP 服务 `http://169.254.156.220:8000/mcp`；DSH profile `C:\Users\31484\.dsh\profiles\desktop\cordis.patch.yml` 的 `windows-vm-mcp` 行连接它。在 DSH 里先 `mcp__windows_vm__load_tools`（如 `Screenshot` / `PowerShell` / `Wait` / `Move` / `Click` / `Type`），再调用；`mcp__windows_vm__Screenshot` 不接受 `use_vision` / `use_ui_tree`，用默认参数。Windows-MCP 的 `config.toml` / 启动参数 `--ip-allowlist` 与 guest 防火墙都必须包含主机 VMnet1 地址（当前 `169.254.156.119`）；否则 HTTP 会返回 `403 Forbidden: <IP> is not in the IP allowlist`。辅助脚本 `D:\VMs\Win11-FloatLite\vmctl.ps1`（`put/get/ps/py/shot/exec`，默认目标 `169.254.156.220:8111`）与 `rfb.py`（VMware 内置 VNC `127.0.0.1:5901` 截图/键鼠）。
- **主机代理**：guest 无直连外网。主机启动 `D:\VMs\Win11-FloatLite\vm-proxy.py`（Python stdlib，`0.0.0.0:8888`，`ALLOWED` 含当前 guest 地址与历史地址，日志只记 host）：
  ```powershell
  & "C:\Users\31484\.dsh\dsh-runtimes\dsh-primary-runtime\dependencies\python\python.exe" "D:\VMs\Win11-FloatLite\vm-proxy.py"
  ```
- **guest 代理设置**（已配置；重装或主机 VMnet1 地址变化后重做）：WinINet `HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings` 的 `ProxyEnable=1`、`ProxyServer=169.254.156.119:8888`、`ProxyOverride=169.254.156.119;169.254.156.220;localhost;127.0.0.1;<local>`；WinHTTP：
  ```powershell
  netsh winhttp set proxy proxy-server="169.254.156.119:8888" bypass-list="169.254.156.119;169.254.156.220;localhost;127.0.0.1"
  ```
- **下发 exe**：主机 `python -m http.server 8123 --bind 0.0.0.0 --directory D:\MyFiles\projects\floatlite\target\release`；guest 下载到 `C:\FloatLiteTest\floatlite.exe`（例如 `Invoke-WebRequest http://169.254.156.119:8123/floatlite.exe -OutFile C:\FloatLiteTest\floatlite.exe`），或用 `vmctl.ps1 put .\target\release\floatlite.exe -Remote C:\FloatLiteTest\floatlite-new.exe`。
- **测试数据与真实 AI 配置**：guest 数据目录 `C:\Users\tester\AppData\Local\FloatLite`（`config.json`、`selection.json`、`history`、`logs`）。真实配置 + Windows 凭据按 D025 使用；主机 helper `D:\VMs\Win11-FloatLite\serve-env.ps1 -Token <一次性令牌> -ConfigPath "$env:LOCALAPPDATA\FloatLite\config.json"` 在 `0.0.0.0:8124` 只服务 guest 一次（guest 请求 `http://169.254.156.119:8124/env?token=<一次性令牌>`），由 guest 写入凭据 `FloatLite/AI-API-Key`（generic，LocalMachine）。密钥不打印、不落仓库 / 日志 / 截图。
- 验收记录写清环境（VM / 分辨率 / DPI）；主机 2560×1600@150% 的历史数据仅作对照。

## 8. 搜索固定评测（真实端点，消耗额度）

评测手册、题集字段、指标读法与 013c 复测协议见 [eval/README.md](eval/README.md)；入口是 ignored 测试 `live_search_eval_manual`。全量 35 题 × 3 模式 = 95 次真实调用（上次约 640 s），会消耗真实 API 额度；只想看一部分用 `FLOATLITE_EVAL_MODES` / `FLOATLITE_EVAL_FILTER` 限定，产物分别是 `eval/search-eval-report.json`（全量）与 `eval/search-eval-report.partial.json`（子集），每次跑完先另存。
