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

## 开工阅读（按需，不全读）

1. `CURRENT.md` —— 当前任务、状态与验收标准（它指向当前切片或 issue），开工只读这一个入口
2. 需要改代码时：`docs/FILEMAP.md` —— 唯一文件地图、端到端链路、症状 → 先看哪里
3. 需要历史细节时只按关键字查：`README.md`（概览/实测）、`LOG.md`（历史记录）、`TROUBLESHOOTING.md`（实测坑）、`docs/decision-log.md`（按编号/主题查不可逆决策）；不要整读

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

唯一来源：`docs/FILEMAP.md`（每文件职责、端到端链路、症状 → 文件排障表）。新增 / 移动 / 删除源文件或改变模块职责时只更新该表；新文件顶部写 1–2 行 `//!` 职责注释。

修 Bug：先按 `docs/FILEMAP.md` 的「症状 → 先看哪里」定位，只读相关文件；纯逻辑先补/跑单测。

## 一次会话一个切片

- 开工：看 `CURRENT.md` → 打开它指向的 `SLICES/<编号>.md`（或 `docs/issues/`）；选片后在 `SLICES/<编号>.md` 写这一片的一页纸（为什么 / 做什么 / 不做什么 / 验收与证据方式 / 涉及文件 / 风险），并把 `CURRENT.md` 的“任务”指向它、写清验收标准、状态改为“进行中”。一个批次可包含多个 issue。
- 干活：只做当前片文件里的事；遇到新坑先记 `TROUBLESHOOTING.md`。
- 收工：逐条验收并留证据 → 更新 `SLICES/<编号>.md` 验收记录、`LOG.md`、`SLICES/README.md` 索引 → `git commit` + tag（如 `slice-001`）。`LOG.md` 记用时、结果、教训、遗留。`CURRENT.md` 只由人工验证后改为“已完成”；AI 不自行改完成状态。
- 未解决事项只认两处台账：待开 / 进行中的切片在 `SLICES/README.md` 与 `CURRENT.md`，暂不做的问题在 `docs/issues/`；已完成片只留档案，历史看 `LOG.md` 与 git 标签。

## 当前状态

- 已完成切片 001–006d、007a、007b、008、009、010、011 与 012（tag `slice-001` … `slice-006d`、`slice-007a`、`slice-007b`、`slice-008`、`slice-009`、`slice-010`、`slice-011`、`slice-012`），205 个单元测试通过 / 2 ignored，完整 `check.ps1` → `CHECK OK`（007b 联网搜索与引用含 2026-12-23 搜索返修；008 对话视觉重做；009 对话图片预览与复制/另存；010 划词工具条收起与结果卡固定/关闭；011 搜索智能化、检索状态行与行内来源；012 免 key 搜索通道 Keenable 优先、检索词清洗与状态行绑定回答）。
- **012b 对话排版与界面清理已交付并人工验收通过（tag `slice-012b`）**；下一片按 D036 做 013a「工具调用循环与联网搜索工具化（`web_search`）」（含 open 的 ISSUE-0030；013b `read_page` + 完整评测随后，原 013 本地只读工具顺延 014，见 `SLICES/013b.md` / `SLICES/014.md`）。已完成片档案在 `SLICES/`，最新验收记录在 `SLICES/012b.md` 与 `LOG.md`。
- 问题台账只认 `docs/issues/README.md`（open / deferred；已解决问题按约定删除，历史见 `LOG.md`）；新建 issue 的编号规则与水位见该 README，与 `docs/decision-log.md` 的 D 编号互相独立，不要在其他文档再维护第二份问题清单。
- 各片交付、实测内存与验收截图见 `LOG.md`、`README.md`、`docs/shots/`；不要在这里追加流水账。
