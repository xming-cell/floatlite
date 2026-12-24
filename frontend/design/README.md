# FloatLite 视觉设计基线 · 002

默认主题：**瓷白松石（组件 02 + 配色 02）**。本目录是 002 切片的静态视觉稿与原生层规范，不接入真实功能。

## 选型与范围

- 2026-12-16 评审：用户看过四套组件与配色研究稿后，选择 **组件 02 + 配色 02** 作为默认主题。
- `sheet-02.html` 为默认主题来源：浅色画布、松石绿主色、衬线标题、10–14px 圆角、克制留白。
- `sheet-01.html`（精密仪器）、`sheet-03.html`（墨绿黄铜）、`sheet-04.html`（瑞士红白）保留为后续扩展主题；本片**不实现**主题切换。
- 002 只做静态视觉稿、tokens 和规范：不改 `src/`、`frontend/src/`、`Cargo.toml`、窗口、托盘或 IPC；不接真实 AI、设置、持久化。
- 001 的悬浮球仍是蓝色渐变圆 + 三颗白点；本目录中的新悬浮球只是规范，落地另立任务。
- 2026-12-16 评审修订：窗口改为 20px 圆角（`--r-window`）并加细描边；输入区改为 20px 圆角（`--r-composer`）；删除空态快捷 chips；输入区左下改为圆形加号，展开“上传文件或图片 / 截图提问”；修复输入框焦点方框穿透；新增 AI 配置屏并从设置进入。
- 2026-12-17 图标修订：新增桌面 / 应用图标，初版为扁平主标识（松石圆角方块 + 白色气泡，无渐变/描边/三点）；`scripts/gen_icon.py` 生成 9 档 `assets/icon.ico`（16–128 DIB + 256 PNG，≤16 去透明边距）；主标识气泡比例统一为构造规范的 16 / 24，界面内 `.mark` 同步放大气泡。
- 2026-12-17 补充设计：应用图标外观改为**双气泡**（保留主气泡路径，右上加一枚小气泡；界面 `.mark` 仍为单气泡）；新增 10 张展示板覆盖划词、内容、输入、反馈、历史、设置、引导、菜单、003 快窗与图标实验室；`settings.html` 增补设置项并可滚动；`native.html` 同步双气泡；`index.html` 收录全部新板；全系统划词列入 006，本目录只给视觉规范。
- 2026-12-19 划词返工设计（006c / 006d）：新增 `screens/selection-v2.html`（1452 宽展示板），给出工具条 v2（006c 四按钮 AI 搜索 / 翻译 / 总结 / 复制；006d 末尾加「朗读」并支持「停止」）、结果卡 v2（420 宽、最大高 560、header / 语言行 / 正文 / 底部追问 composer）、严格↔智能上下文菜单、追问进入面板流程与面板 mock、006d 朗读按钮 / 声音菜单 / 规则。旧工具条「追问」与独立追问卡在 006c 移除；豆包式推荐追问 chips 不做。本板为静态视觉稿；006c 已于 2026-12-21 实现并验收（tag `slice-006c`），006d 运行时尚未实现（下一片）。

## 从这里看

- 入口图集：`index.html`（5 屏主稿、状态板、原生层规范、10 张补充设计展示板、四套研究稿）。
- 主界面（420 × 600）：`screens/empty.html`、`screens/chat.html`、`screens/history.html`、`screens/settings.html`、`screens/ai.html`。
- 展示板：`screens/states.html`（8 个叠加状态，1380 × 1719）、`screens/native.html`（原生层规范，1380 × 1501）；补充设计 11 张：`selection-v2.html`（006c / 006d 划词 v2，1452 × 3062），其余 10 张均为 1380 宽：`selection.html`（1282）、`content.html`（966）、`input.html`（1298）、`feedback.html`（1070）、`history-more.html`（1600）、`settings-more.html`（1620）、`onboarding.html`（1130）、`menus.html`（965）、`quick-window.html`（1216）、`icon-lab.html`（1166）。
- 研究稿：`sheet-01.html` … `sheet-04.html`（组件库 + 色板，默认主题为 02）。
- 本地预览：`pnpm --dir frontend dev` 后打开 `http://127.0.0.1:5173/design/index.html`，或直接打开 `index.html`（无脚本、无外部资源）。
- 验收证据：`docs/shots/002-overview.png`、`002-screen-*.png`、`002-states.png`、`002-native.png`、`002-selection.png` / `002-content.png` / `002-input.png` / `002-feedback.png` / `002-history-more.png` / `002-settings-more.png` / `002-onboarding.png` / `002-menus.png` / `002-quick-window.png` / `002-icon-lab.png`、`002-components-01..04.png`、`002-component-compare.png`。

## 界面与状态清单

### 主界面

| 页面 | 内容 |
| --- | --- |
| 空态 · 新会话 | 编辑式 hero、聚焦态 composer、圆形加号按钮、发送禁用；无快捷 chips |
| 对话 · 已有内容 | 用户气泡、助手身份（mark + 字标 + 时间）、正文、PowerShell 代码块、复制 / 重新生成、聚焦态 composer |
| 历史 · 五个会话 | 返回、标题、加号、关闭；搜索框；今天 / 更早分组；5 个示例会话；5 个会话计数与清空入口 |
| 设置 | 外观（浅色 / 深色 / 系统，主题：瓷白松石默认，墨色仪表 / 黄铜 / 瑞士红白为提案）、AI 配置入口、交互（全局热键、打开时聚焦、关闭后立即释放 WebView2）、语言与数据（简体中文、导出 / 清空历史）、隐私（凭据管理器说明）、关于（0.0.1 / 检查更新）、退出；内容可滚动，底部版本 / Esc 固定；更细的状态见 `settings-more.html` |
| AI 配置 | 接口类型 / 接口地址 / 模型；Windows 凭据管理器状态与“设置密钥…”入口；测试连接与保存 |

历史、设置与 AI 配置里的列表、开关、字段和按钮都是视觉提案；多会话、设置持久化、供应商/协议、连接测试与保存行为留给后续切片。AI 配置**不包含明文密钥输入框**：密钥只由 Rust 侧通过 Windows 凭据管理器读写，面板只显示状态；生成密钥的操作走原生安全流程。

### 状态板 `screens/states.html`

状态作为主界面的叠加，不另起页面：

1. S1 加载 / 恢复会话：骨架 + “正在恢复…” + 禁用 composer。
2. S2 流式生成：部分回答 + 光标、titlebar 旋转标记、composer 停止按钮。
3. S3 错误重试：“连接中断”、危险色 alert、重试按钮。
4. S4 复制成功：toast “已复制到剪贴板”。
5. S5 清空历史确认：历史背景 + scrim + 居中 modal“清空全部历史？”。
6. S6 005 输入区扩展：截图附件 OCR 识别中、语音附件 ASR 转写中（预留视觉状态；005 已实现图片附件，OCR / ASR 未实现）。
7. S7 历史为空：居中 mark + “还没有会话”。
8. S8 输入区加号菜单：原生 `details` 向上展开，含“上传文件或图片”“截图提问”；静态演示，运行时 005 已接入上传 / 截图提问 / 共享屏幕三项。

### 原生层规范 `screens/native.html`

1. 界面标识构造：24 × 24 网格、圆角 8、单气泡路径、8 单位安全留白、最小尺寸 16；应用 / 桌面图标用双气泡，见第 7 项。
2. 尺寸与锁定组合：16 / 18 / 22 / 24 / 32，mark22 + 字标（衬线 14 / 700 / .02em，间距 8）。
3. 托盘图标：双气泡（`preview/app-icon/` 的 16 / 20 / 24 / 32），浅色 / 深色任务栏示例，提示文本 FloatLite。
4. 悬浮球：64 逻辑像素，松石圆 + 白色双气泡（主气泡 + 右上小气泡，与应用图标同构）；静息 / 悬停 / 按下 / 拖动 / 展开五种状态。2026-12-18（D024）由旧单气泡改为双气泡；静态稿 `screens/native.html` 的悬浮球图示仍为旧单气泡，未重绘。
5. 003 快窗边界：与面板共用 420 × 600 rect、20px 窗口圆角、44px 标题栏；热键 → 首帧 ≤ 150ms 是 003 的预算。
6. Do / Don’t：不旋转、不拉伸、不叠加渐变；不用其他符号替换气泡；不把标识放进多色彩背景。
7. 桌面 / 应用图标：**双气泡**（主气泡 + 右上小气泡），256 母版、9 档输出（16 / 20 / 24 / 32 / 40 / 48 / 64 / 128 / 256）；桌面 48、开始菜单 32、任务栏 24 的场景示例；资源已落 `assets/icon.ico`（119335 bytes，9 entries，SHA-256 `B49E7A1192A272DF673D8106CE0281AECD57E8FB00D044A9E120AEEF60047090`），exe 自身 RT_ICON 已由 `build.rs` 调用 `rc.exe` 嵌入 9 档（ISSUE-0003，D021）。

### 组件研究稿

`sheet-02.html` 共 13 张组件卡：窗口栏 / 状态栏、按钮、图标按钮、输入框、输入区、选择控件、快捷操作与标签、列表项、消息块、代码块、菜单、反馈、加载与空态；每张卡带真实状态（hover / disabled / loading / error / selected 等）。

## tokens 与使用规则

- **唯一面向产品的色值来源是 `tokens.css`**。`index.html`、5 张主稿、展示板与补充设计只引用 `var(--…)`，不写 hex / rgb / rgba。
- 四张 `sheet-0N.html` 是选型历史，各自保留原始主题变量和色板标注（它们正是默认主题 02 的来源）；不要从它们复制新色值到产品页面。
- 新页面只 link 需要的样式：5 张主稿用 `tokens.css` + `kit.css`；`states.html` / `native.html` 与补充设计板再加 `board.css`；`index.html` 只 link `tokens.css`，其余为仅引用变量的自有内联 CSS。
- 默认主题关键值（`tokens.css`）：

| 语义 | token | 值 |
| --- | --- | --- |
| 画布 | `--canvas` | `#EEF1ED` |
| 表面 | `--surface` | `#FFFFFF` |
| 正文 | `--text` | `#1B2320` |
| 次要文字 | `--muted` | `#6B7772` |
| 主色 | `--accent` | `#0E7C6B` |
| 危险 | `--danger` | `#C2452D` |
| 描边 | `--border` | `#D7DDD7` |

- 字号梯队 `--fs-2xs`（9px）到 `--fs-5xl`（38px）；行高 / 字距 / 字重也都在 tokens 中。
- 字体只用系统字体：衬线标题 `Songti SC / STSong / SimSun`，正文 `Segoe UI Variable / Segoe UI / Microsoft YaHei UI`，等宽 `Cascadia Mono / Consolas`。
- 关键布局 token：`--panel-w: 420px`、`--panel-h: 600px`、`--titlebar-h: 44px`、`--statusbar-h: 28px`、`--composer-h: 42px`、`--control-h: 38px`、`--icon-btn: 34px`、`--mark: 22px`、`--orb-size: 64px`。
- 圆角：`--r-xs: 6px`、`--r-sm: 8px`、`--r-md: 10px`、`--r-lg: 12px`、`--r-xl: 14px`、`--r-2xl: 16px`；窗口 `--r-window: 20px`、输入区 `--r-composer: 20px`；主标识圆角 `--r-mark: 8px`；用户气泡 `--r-bubble-user: 16px 16px 4px 16px`。
- 动效使用 `--dur-fast`（120ms）/ `--dur-base`（180ms）/ `--ease`；所有页面尊重 `prefers-reduced-motion`。
- `--demo-*` 只用于展示板（任务栏示例、网格、氛围），不可进入产品壳。
- 补充设计新增 token：划词 `--selection-bg` / `--selection-line` / `--surface-toolbar`；主题选择器预览 `--theme-instrument-*` / `--theme-brass-*` / `--theme-swiss-*`（仅主题卡片提案，不代表已实现主题切换）；图标实验室桌面场景 `--demo-desk-*`（仅展示用）。
- 2026-12-19 划词 v2（006c / 006d）新增 token：浮动阴影 `--shadow-float` / `--shadow-float-strong`；工具条 `--sel-toolbar-h: 40px` / `--sel-toolbar-radius: 14px` / `--sel-tool-h: 32px` / `--sel-tool-radius: 10px` / `--sel-tool-font: 12px`；结果卡 `--sel-card-w: 420px` / `--sel-card-max-h: 560px` / `--sel-card-radius: 18px` / `--sel-card-header-h: 48px` / `--sel-composer-h: 40px` / `--sel-body-pad: 16px`；间距 `--sel-gap: 8px` / `--sel-offset-y: 12px`。原生 GDI 实现按同一组逻辑像素落地。

## 文件清单

```text
frontend/design/
  index.html              最终视觉基线图集
  tokens.css              唯一产品色值源 + 字号 / 间距 / 圆角 / 阴影 / 布局 tokens
  kit.css                 组件样式（按钮、输入、消息、代码块、菜单等）
  board.css               展示板布局（1380 宽）
  sheet-01..04.html       四套组件 + 配色研究稿（02 = 已选默认）
  screens/
    empty.html chat.html history.html settings.html ai.html   5 张 420×600 主稿
    states.html           8 个叠加状态
    native.html           原生层规范（双气泡图标）
    selection.html content.html input.html feedback.html history-more.html
    selection-v2.html      006c / 006d 划词工具条与结果卡 v2（1452 宽）
    settings-more.html onboarding.html menus.html quick-window.html icon-lab.html
                          10 张 1380 宽补充设计展示板（另 selection-v2 为 1452 宽）
  preview/                index.html 使用的本地缩略图
    screen-empty.png screen-chat.png screen-history.png screen-settings.png screen-ai.png
    screen-states.png screen-native.png screen-selection.png screen-content.png
    screen-input.png screen-feedback.png screen-history-more.png screen-settings-more.png
    screen-onboarding.png screen-menus.png screen-quick-window.png screen-icon-lab.png
    screen-selection-v2.png
    01.png 02.png 03.png 04.png
    app-icon/                采用稿（双气泡）16–256 应用图标 PNG
    app-icon-v1/             旧版单气泡 9 档备份
    app-icon-candidates/     4 套图标候选（double-bubble / stack / spark / ring）
    app-icon/{16..256}.png   采用稿 9 档（native.html / icon-lab.html 使用）
  README.md
docs/shots/
  002-overview.png                    最终图集（1440×2165）
  002-screen-*.png                    5 张主稿（840×1200，DPR2）
  002-states.png 002-native.png       状态板 / 原生层规范
  002-components-01..04.png           组件研究稿截图
  002-component-compare.png           组件研究稿 2 列总览
```

## 已做的验证（2026-12-16 初测，2026-12-17 评审修订 / 图标修订 / 补充设计后复测）

- Vite dev server + Edge headless（CDP）在 420×600 实测：5 张主稿（含 AI 配置）`scrollWidth/Height = 420/600`，无越界元素，控制台错误 0。
- 初版展示板实测：`states.html` 宽 1380 / 高 1719（8 个状态），`native.html` 宽 1380 / 高 1105，无横向溢出，控制台错误 0。
- 初版 `index.html` 在 1440 宽实测：页面 1440×2165，11 张图片全部加载（`naturalWidth > 0`），16 个链接可用，无失败请求，控制台错误 0。
- 完整门禁（2026-12-16）：`scripts/check.ps1` 退出码 0 且输出 `CHECK OK`（前端 typecheck/build、cargo fmt/clippy、18 tests passed、release build；验收记录见 `SLICES/002.md` / `LOG.md`）。
- 修订后复跑完整门禁（2026-12-17）：`scripts/check.ps1` 退出码 0 且输出 `CHECK OK`（前端 dist/index.html 68.65 kB、18 tests passed、release build 7.26 s）。
- 补充设计复测（2026-12-17，Edge headless CDP，file://）：`settings.html` 840×1200（420×600，DPR2）；`native.html` 1380×1501；`selection` 1380×1282；`content` 1380×966；`input` 1380×1298；`feedback` 1380×1070；`history-more` 1380×1600；`settings-more` 1380×1620；`onboarding` 1380×1130；`menus` 1380×965；`quick-window` 1380×1216；`icon-lab` 1380×1166；`index.html` 1440×5454，21 张图片全部加载、27 个链接、0 控制台错误、`scrollWidth = 1440`。
- 应用图标复测（2026-12-17，双气泡）：`scripts/gen_icon.py` 输出 `assets/icon.ico` 119335 bytes / 9 entries / SHA-256 `B49E7A1192A272DF673D8106CE0281AECD57E8FB00D044A9E120AEEF60047090` 与 `preview/app-icon/*.png`；旧稿备份 `preview/app-icon-v1/`，4 套候选在 `preview/app-icon-candidates/`。
- 完整门禁（补充设计后）：`scripts/check.ps1` 退出码 0 且输出 `CHECK OK`（前端 dist/index.html 68.65 kB（gzip 27.53 kB）、cargo fmt/clippy、18 tests passed、release build 9.92 s）。

- 006c / 006d 划词 v2 设计复测（2026-12-19，Chrome 159 headless + CDP，file://）：`selection-v2.html` 1452×3062（含滚动条时 scrollWidth 1430），页面只引用 tokens var()、无 hex / rgb / rgba、无外部资源，控制台错误 0；`index.html` 1440×6769，22 张图片全部加载、28 个链接、控制台错误 0；预览缩略图 `preview/screen-selection-v2.png` 1380×2910；截图 `docs/shots/006c-design-board.png`（1452×3062）与 top / mid / bot 裁剪。静态渲染不是 006c / 006d 运行时验收。

## 已知边界

- 001 悬浮球实现已按 002 稿落地（ISSUE-0004，D021）；2026-12-18 005 将气泡由单气泡改为双气泡（D024）；本目录静态稿的悬浮球图示仍为旧单气泡。
- 应用图标资源已更新并被运行时窗口 / 托盘通过 `src/app.rs:32` 的 `include_bytes!` 读取；`target/release/floatlite.exe` 的 RT_ICON 已由 `build.rs` 调用 `rc.exe` 嵌入 9 档（ISSUE-0003，D021）；桌面 / 开始菜单仍没有安装指向 floatlite 的快捷方式（005 也未新建）。
- 003 的快窗只在原生层规范中给出视觉边界，不包含子进程或 WebView2 生命周期实现。
- 005 已实现图片附件与截图提问（上传 / 截图提问 / 共享屏幕，GDI BitBlt + 选区）；OCR、一次性翻译、截图动作条、本地 ASR 与本地 LLM worker 未实现（ISSUE-0012 / 0013，deferred）。
- 006a / 006b 已实现旧版全系统划词工具条（5 按钮）与追问卡；`selection.html` 是其旧视觉规范。006c / 006d 的新视觉与时序在 `selection-v2.html`（4 按钮工具条、结果卡、底部追问进面板、朗读与换声），运行时尚未实现；006c 已移除旧工具条「追问」与独立追问卡，006d 朗读仍待实现。
- 设置页的外观模式 / 主题切换、热键录制、语言与数据、检查更新、退出确认，以及引导 / 菜单 / 历史更多 / 反馈 / 输入增强均为视觉提案，不含运行时行为；003 快窗仅视觉边界。
- AI 配置屏的接口类型 / 地址 / 模型 / 测试连接 / 保存 / 设置密钥都是视觉提案，不含真实网络请求或密钥录入；密钥只由 Rust 侧通过 Windows 凭据管理器处理。
- 输入区加号菜单在静态稿中是原生 `details` 的静态展开演示；运行时 005 已接入上传图片 / 截图提问 / 共享屏幕三项。
- 本目录不使用外部字体、CDN 或 UI 库；界面图标为内联 SVG，应用图标为 `assets/icon.ico` 生成的本地 PNG 预览。
