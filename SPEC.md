# SPEC · 002 界面视觉设计（视觉基线 + 静态稿）

## 一句话目标
在 420×600 逻辑像素面板（144 DPI 下实际约 630×900）这一真实约束内，先确定 FloatLite 的视觉语言，再产出可落地的设计 token 与关键界面静态稿，让后续 003 面板重构和 004 AI 对话“按稿施工”，不再边写功能边改风格。

## 为什么现在做
- 用户希望尽早确定视觉方向和基础元素（字距、颜色、Logo 等），避免功能完成后返工。
- dev 模式（Vite + `--dev-url`）已打通：改前端无需重编 exe，适合快速试视觉。
- 视觉片不改 Rust 和窗口架构，与 003 的面板进程重构完全解耦；两片不会互相卡住。

## 主稿形式（2026-12-16 已确认）
- 采用：仓库内静态 HTML/CSS 稿，放 `frontend/design/`，用现有 Vite dev server 直接预览（`/design/...`）或直接打开文件；颜色、间距、字号、圆角用 CSS 变量集中定义，Logo 用内联 SVG。
 过程：首轮 3 个 420×600 方向稿（`a.html` 极光 / `b.html` 宣纸 / `c.html` 终端）被用户否决（颜色不是主要问题，组件设计过于套路、廉价），改为先看组件。产出 `sheet-01.html` 精密仪器 / `sheet-02.html` 瓷白松石 / `sheet-03.html` 墨绿黄铜 / `sheet-04.html` 瑞士红白四套研究稿：每张 13 件组件（按 420 px 面板宽度绘制）+ 7 色色板；`index.html` 为最终视觉基线图集。
 选型结果（2026-12-16）：**默认主题 = `sheet-02.html` 瓷白松石（组件 02 + 配色 02）**；`sheet-01` / `sheet-03` / `sheet-04` 保留为后续扩展主题，本片不实现主题切换。最终交付：`tokens.css` / `kit.css` / `board.css`、5 张 420×600 主稿（`screens/empty|chat|history|settings|ai.html`）、`screens/states.html`（8 个状态）、`screens/native.html`（Logo / 托盘 / 桌面与应用图标 / 悬浮球 / 003 快窗边界）和 `frontend/design/README.md`。
评审修订（2026-12-16 反馈，2026-12-17 收尾）：窗口 20px 圆角 + 细描边、输入区 20px 圆角、删除空态快捷 chips、输入区加号菜单（上传文件或图片 / 截图提问）、修复输入框焦点方框穿模、新增 AI 配置屏（从设置进入；仅视觉提案，不接收明文密钥）。
 图标修订（2026-12-17 第 6 项反馈）：补设计桌面 / 应用图标，沿用扁平主标识（松石圆角方块 + 白色气泡，无渐变/描边/三点）；重写 `scripts/gen_icon.py`，生成 9 档 `assets/icon.ico`（16–128 32bpp DIB + 256 PNG，≤16 去透明边距）；界面内 `.mark` 气泡比例统一为构造规范的 16 / 24。

## 做完能演示什么
 1. 4 套组件与配色研究稿（`sheet-01..04.html`，每套 13 件组件 + 7 色色板）与总览图集 `index.html`，可在浏览器直接查看与并排对比。
 2. 用户选定默认主题后，产出该方向的完整视觉基线：
   - design tokens：颜色（背景/表面/文字/强调/成功/错误）、字体与字号、行高、字距、间距、圆角、阴影/描边、动效时长；
   - Logo / 图标规范：悬浮球（64 逻辑像素）、托盘图标、面板内的小标记；给出尺寸、配色、SVG 或绘制参数；
   - 关键界面/状态：面板主界面、对话态占位、加载/错误态、按钮/输入框/卡片等基础组件。
3. `frontend/design/README.md` 记录选型结论、tokens 用法与状态清单；选定方向写入 `LOG.md`。

## 不做什么
- 不改 `src/`（Rust）、窗口行为、IPC、WebView2 生命周期（属于 003）。
- 不接 AI 对话/SSE/设置/持久化（属于 004/005）。
- 不在本片实现新的悬浮球 GDI 绘制；悬浮球仍为 001 的蓝色三点。托盘 / 窗口图标随第 6 项修订更新 `assets/icon.ico`，通过现有 `include_bytes!` 生效，未改 Rust 代码；exe 自身 RT_ICON 嵌入留给 003。
- 不做多主题/浅色深色切换（默认只定一个主题，除非选型包含主题系统）。
- 不引入 UI 组件库、外部字体、外部图片/CDN（沿用 D002）。

## 验收
| # | 验收项 | 预期 |
|---|--------|------|
| 1 | 静态稿可预览 | `pnpm --dir frontend dev` 后打开 `http://127.0.0.1:5173/design/<file>`，无控制台错误，420×600 面板框正确 |
 | 2 | 组件与配色选型 | 至少 4 套组件/配色稿供选；用户分别明确“组件用第几张、配色用第几张”，并记入 LOG；未选定不算完成 |
| 3 | tokens 完整 | 颜色/字号/字距/行高/间距/圆角/阴影/动效时长集中定义，静态稿实际引用 |
| 4 | 关键界面齐全 | 主界面 + 对话占位 + 加载/错误态 + 基础组件（按钮/输入/卡片） |
| 5 | 视觉元素 | 颜色、字距、Logo/图标规范都有明确值，标注逻辑尺寸（420×600；球 64） |
| 6 | 约束 | 无外部网络资源；无 UI 库；无 Rust 改动；`frontend/src` 行为不变 |
| 7 | 门禁 | 完整 `scripts/check.ps1` 退出 0 且输出 `CHECK OK`（仅在静态稿落库后） |

## 验收记录（2026-12-16）

| # | 结果 | 证据 |
|---|------|------|
| 1 | ✅ | Vite dev server + Edge headless CDP：5 张主稿（含 AI 配置）在 420×600 下 `scrollWidth/Height=420/600`、无越界、控制台错误 0；展示板与图集同样无错误（见 `LOG.md` / `frontend/design/README.md`）。 |
| 2 | ✅ | 用户评审四套研究稿后选择 **组件 02 + 配色 02（瓷白松石）** 为默认主题；选择过程与四套稿记录在 `LOG.md`、`frontend/design/README.md` 与 D011。 |
| 3 | ✅ | `tokens.css` 集中定义颜色/字号/行高/字距/字重/间距/尺寸/圆角/阴影/动效；5 张主稿、2 张展示板与 `index.html` 实际引用 `var(--…)`；原始色值只在 `tokens.css` 与选型历史 `sheet-0N.html`。 |
| 4 | ✅ | 5 张 420×600 主稿（空态/对话/历史/设置/AI 配置）+ 8 状态展示板 + 原生层规范；另保留四套 13 组件研究稿。 |
| 5 | ✅ | tokens 给出颜色、字距、字号、间距、圆角、动效的明确值；`native.html` 给出 Logo（24 网格 / 圆角 8 / 最小 16）、托盘 16–32、桌面 / 应用图标（256 母版、9 档）、悬浮球 64 与 003 快窗边界；面板 420×600。 |
| 6 | ✅ | 无外部字体/图片/CDN/UI 库；未改 `src/`、`frontend/src/`、`Cargo.toml`；工作树改动为静态稿、截图与文档，加上 `assets/icon.ico` 与 `scripts/gen_icon.py`。 |
| 7 | ✅ | 2026-12-16 完整 `scripts/check.ps1` → 退出码 0、`CHECK OK`（前端 typecheck/build、cargo fmt/clippy、18 tests passed、release build 成功）。 |

## 涉及文件
 - 新增：`frontend/design/`（静态稿、`tokens.css`、`kit.css`、`board.css`、研究稿、`README.md`）、`docs/shots/002-*.png`
 - 更新：`SLICES.md`、`SPEC.md`、`LOG.md`、`README.md`、`AGENTS.md`、`TROUBLESHOOTING.md`、`docs/decision-log.md`
 - 阅读：`DEV.md`（dev 模式启动/查看）
- 不改：`src/`、`Cargo.toml`、`frontend/src/`

## 风险
1. 设计稿和实现漂移：tokens 和组件名在静态稿与 Vue 中保持一致，003/004 开工前先对稿。
2. 悬浮球/托盘是 Rust 原生层绘制：CSS 不能直接复用，需要把色彩、尺寸、路径/矢量图写清楚；落地另做并实测。
3. 字体度量：只用系统字体（Segoe UI Variable / Microsoft YaHei UI 等），并保留 fallback；不要依赖外部字体。
4. 预览范围：`frontend/design/*.html` 不被 `frontend/index.html` 引用时不会进 `vite build` 产物；收工时确认 dist 大小未受影响。

## 评审修订验收（2026-12-16 反馈，2026-12-17 复测）

- 5 项修订均已落到静态稿：窗口/输入区圆角、删除快捷 chips、焦点穿模修复、AI 配置屏、加号菜单（含 S8 展开态）。
- 复测：5 张主稿 420×600、`scroll 420×600`、无越界、控制台错误 0；`states.html` 1380×1719（8 状态）；`native.html` 1380×1105；`index.html` 1440×2165、11 张图全部加载、16 个链接可用、0 错误。
- 完整 `scripts/check.ps1`：退出码 0、`CHECK OK`（前端构建 68.65 kB，18 tests passed，release build 7.26 s）。

- 用户反馈：桌面 / 应用图标还没有设计（旧版本为蓝渐变圆 + 白色气泡 + 三颗蓝点）。
- 交付：`scripts/gen_icon.py` 重写并生成 `assets/icon.ico`（118657 bytes / 9 entries；16–128 32bpp DIB、256 PNG）与 `frontend/design/preview/app-icon/*.png`；`screens/native.html` 新增 07 桌面 / 应用图标卡（256 母版、9 档、桌面 48 / 开始菜单 32 / 任务栏 24 场景）；`.mark` 气泡比例统一为 16 / 24，`kit.css`、`sheet-02.html`、`index.html`、`native.html` 同步。
- 实测：`native.html` 1380×1483；5 张主稿 420×600；`states.html` 1380×1719；`sheet-02.html` 1380×1108；`index.html` 1440×2165，11 张图片全部加载、16 个链接、0 控制台错误；`gen_icon.py` 重跑输出 SHA-256 `6812652a94fa…` 一致，ICO 9 档尺寸 16–256。
- 完整 `scripts/check.ps1`（2026-12-17）：退出码 0、`CHECK OK`（前端 dist/index.html 68.65 kB / gzip 27.53 kB，18 tests passed，release 构建 9.29 s）。未改 `src/`、`frontend/src/`、`Cargo.toml`。
- 本修订未改 `src/`、`frontend/src/`、`Cargo.toml`；`slice-002` tag 仍指向原始 002 提交，不移动已推送 tag。

## 图标修订验收（2026-12-17 第 6 项反馈）

- 交付：`scripts/gen_icon.py` 重写并生成 `assets/icon.ico`（当时 118657 bytes / 9 entries；16–128 32bpp DIB、256 PNG）与 `frontend/design/preview/app-icon/*.png`；`screens/native.html` 新增 07 桌面 / 应用图标卡；`.mark` 气泡比例统一为 16/24。
- 实测：`native.html` 1380×1483；5 张主稿 420×600；`states.html` 1380×1719；`sheet-02.html` 1380×1108；`index.html` 1440×2165（11 图 / 16 链接 / 0 错误）；`gen_icon.py` 重跑 SHA-256 `6812652a94fa…` 一致；完整 `scripts/check.ps1` → `CHECK OK`。
- 结论：通过。该外观随后在“补充设计”中改为双气泡（D014）；9 档尺寸、DIB/PNG 结构、留白规则不变。

## 补充设计（2026-12-17）

### 为什么 / 做什么

- 用户补充要求补齐 002 的视觉缺口：划词与追问、内容排版与消息操作、输入与附件、错误/反馈、历史搜索与管理、设置扩展、首次引导、托盘/悬浮球菜单、003 快窗、应用图标实验室；同时为全系统划词预留 006 切片。
- 新增 10 张展示板（均 `frontend/design/screens/`）：`selection.html`、`content.html`、`input.html`、`feedback.html`、`history-more.html`、`settings-more.html`、`onboarding.html`、`menus.html`、`quick-window.html`、`icon-lab.html`；`settings.html` 增补设置项并可滚动；`native.html` 图标/托盘区同步双气泡；`index.html` 新增“补充设计”一节收录 10 张板。
- 应用图标由单气泡改为双气泡（主气泡路径保留、新增右上小气泡；`--accent` 不变）；`scripts/gen_icon.py` 默认输出 `assets/icon.ico`，四候选在 `preview/app-icon-candidates/`，旧稿备份在 `preview/app-icon-v1/`。
- 006“全系统划词”写入 `SLICES.md`：工具条 + 追问卡片、单次动作不入历史、依赖 003/004/005，视觉边界即 `selection.html`。

### 验收

| # | 验收项 | 结果 |
|---|--------|------|
| 1 | 10 张补充展示板可预览 | ✅ Edge headless CDP（file://）实测，无控制台错误、无坏图；尺寸：selection 1380×1282、content 1380×966、input 1380×1298、feedback 1380×1070、history-more 1380×1600、settings-more 1380×1620、onboarding 1380×1130、menus 1380×965、quick-window 1380×1216、icon-lab 1380×1166。 |
| 2 | 主稿/状态/原生层复测 | ✅ 5 张主稿 420×600；`settings.html` 设置项增补后可滚动，重渲染 840×1200（DPR2）；`states.html` 1380×1719；`native.html` 1380×1501；`sheet-02.html` 1380×1108。 |
| 3 | 图集与证据 | ✅ `index.html` 1440×5454，21 张图片全部加载、27 个链接、0 控制台错误；`docs/shots/002-overview.png` 与 `002-selection/content/input/feedback/history-more/settings-more/onboarding/menus/quick-window/icon-lab.png` 已更新，`002-screen-settings.png` 与 `002-native.png` 已同步。 |
| 4 | 图标 | ✅ `gen_icon.py` 重跑输出 `assets/icon.ico` 119335 bytes / 9 entries / variant=double-bubble，SHA-256 `B49E7A1192A272DF673D8106CE0281AECD57E8FB00D044A9E120AEEF60047090`；9 档 `preview/app-icon/*.png` 更新。 |
| 5 | 约束 | ✅ 未改 `src/`、`frontend/src/`、`Cargo.toml`；未接入真实功能；未引入外部字体/图片/CDN/UI 库；新增 CSS 只使用 `tokens.css` 变量。 |
| 6 | 门禁 | ✅ 2026-12-17 完整 `scripts/check.ps1` → 退出码 0、`CHECK OK`（前端 68.65 kB / gzip 27.53 kB，18 tests passed，release 构建 9.92 s）。 |

### 不做什么

- 不实现 006 的全局钩子/划词工具条；不实现主题切换、热键录制、数据导出、首次引导逻辑；不改 exe 的 RT_ICON 嵌入与 001 蓝色悬浮球。
- 不移动 `slice-002` tag；本次作为 002 的后续提交。

### 涉及文件

- 新增：`frontend/design/screens/{selection,content,input,feedback,history-more,settings-more,onboarding,menus,quick-window,icon-lab}.html`、`preview/screen-*.png`（10 张新板）、`docs/shots/002-{selection,content,input,feedback,history-more,settings-more,onboarding,menus,quick-window,icon-lab}.png`、`preview/app-icon-candidates/**`、`preview/app-icon-v1/**`。
- 更新：`frontend/design/{index.html,tokens.css,kit.css,board.css,README.md}`、`screens/{settings,native}.html`、`scripts/gen_icon.py`、`assets/icon.ico`、`docs/shots/002-overview.png` 等，以及根 `README.md` / `AGENTS.md` / `SLICES.md` / `SPEC.md` / `LOG.md` / `TROUBLESHOOTING.md` / `docs/decision-log.md`（D014、D015）。
