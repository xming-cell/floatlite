# SPEC · 005 图片附件与截图提问（已完成 · 2026-12-18）

> 状态：2026-12-18 用户重定需求并完成，tag `slice-005`；旧版 005（全局截图热键 / 原生截图动作条 / OCR / 翻译）实现已按要求整体回退，本 SPEC 为新版 005 范围。分支 `slice-005`，起点 `805a115`（004 收尾）。
> 用户已确认（2026-12-18）：附件入历史并在重开时显示；对话内可手动保存图片；三项菜单本片全做，上传先支持图片；共享屏幕直接全屏截图进输入框；只保留输入框「+」入口、不加全局热键 / 托盘 / 悬浮球截图项；一次待发一张图，可移除 / 替换；「解释图片 →」与空文本发送都默认发「解释图片」+ 图；追问继续携带该图上下文且不重复上传；OCR / 一次性翻译 / 截图动作条 / 本地 ASR / 本地 LLM worker 不在本片；选区 8 把手 + 整体拖动，Enter 确认、Esc 取消；截图时隐藏面板 / 悬浮球，确认 / 取消后恢复面板并保留草稿；「复制」关闭选区、不自动附加；视觉沿用 002 瓷白松石、菜单结构参考豆包。
> 追加（m01134）：桌面上的「悬浮球」图标（当前松石圆 + 单气泡）改为双气泡改版，并同步设计说明。

## 一句话目标
让对话面板能像豆包一样把「图片」当附件：输入框「+」可上传图片、截图提问（可调选区）、共享屏幕（直接全屏截图）；确认后图片出现在输入框上方并可一键「解释图片 →」，发送后成为会话图片附件（存应用数据、重开历史显示、追问随上下文发送），对话里可手动保存图片。

## 为什么现在做
- 004 已有可用的流式对话 / 历史 / 配置，但视觉模型问答缺少图片入口；用户 2026-12-18 明确以豆包流程为参照重定 005。
- 图片是对话上下文的一部分，需要与现有历史存储、追问上下文、面板重建恢复一起设计，不能只做一次性截图。

## 做什么
1. **输入框「+」菜单（仅输入框入口）**
   - 点击「+」弹出三项菜单：`上传文件或图片`、`截图提问`、`共享屏幕（全屏截图）`；点击外部 / Esc 关闭；002 视觉基线，结构参考豆包。
   - 不注册任何截图全局热键；托盘 / 悬浮球菜单不加截图项。
2. **上传图片**
   - 点击「上传文件或图片」→ `--panel` 子进程原生选择文件对话框（Win32；原计划壳侧，实际在子进程，见 D024）；本片支持 png / jpg / jpeg / webp / bmp，其它类型提示不支持。
   - 解码校验后用 `image` 统一转为 PNG（保留原始尺寸；上限 16 MB 文件 / 16000 像素边长，超限提示）；一次待发一张，新选替换旧的。
3. **截图提问 / 共享屏幕**
   - 「截图提问」：隐藏面板与悬浮球 → 延迟约 120 ms 后 GDI BitBlt 抓取虚拟屏幕（多显示器并集）→ 全屏选区遮罩：8 个白色圆形把手调整、整体拖动、空白处拖出新选区、显示 `宽 * 高` 标签；下方工具条 `复制 / 取消 / 确认`（复制 = 写剪贴板 CF_DIB 并关闭选区，不自动附加；取消 / Esc = 关闭选区；Enter / 确认 = 裁剪并作为待发附件）。
   - 「共享屏幕（全屏截图）」：同样隐藏后抓取全屏，不经过选区，直接进入待发附件。
   - 选区关闭（确认 / 取消 / 复制）后恢复悬浮球并重新打开面板（草稿与前端状态保留）；截图内容不写日志、不落临时文件。
4. **待发附件（输入框上方）**
   - 确认 / 上传后：缩略图（约 64px）+「解释图片 →」chip + 移除按钮；一次一张，移除 / 重新上传 / 替换时替换旧附件；待发附件只存壳内内存，不落盘。
   - 点击「解释图片 →」直接发送「解释图片」+ 图片；输入框为空时点发送同样默认文本「解释图片」+ 图片；有文字时发送「文字 + 图片」；无附件且无文字时仍为不可发送。
   - 发送成功后清除待发附件；可再截图 / 上传下一张。
5. **会话图片附件（持久化与发送）**
   - 发送时把图片写入 `%LOCALAPPDATA%\FloatLite\history\images\<session_id>\<file>.png`；会话 JSON 的用户消息新增可选 `image: { file, width, height, thumbnail }`（thumbnail 为小尺寸 JPEG/PNG data URL，供重开历史直接显示，不依赖额外协议路由）；不生成独立截图文件。
   - 历史重开 / 面板子进程重建后用户消息显示缩略图；历史搜索 / 列表 / 删除 / 清空兼容（删除 / 清空会话一并删除该会话图片目录）；旧 004 历史文件仍可读。
   - 追问时 `build_chat_body` 从磁盘读原图并转 `image_url`（data URL）随该用户消息发送（不重复上传，不改变已有文本消息格式）；重新生成同样携带该图；读图失败报明确错误。
   - 图片以 base64 进入请求体（现有 `BODY_LIMIT_BYTES = 1 MB` 是响应流累计上限，不是请求体上限，未改动；实际请求大小由 16 MB 文件 / 16000 px 输入上限约束）；图片内容不写日志、不进凭据、不进配置。
   - 对话内用户消息图片支持手动「保存图片」：`--panel` 子进程原生保存对话框（默认 PNG 扩展名；原计划壳侧，实际在子进程，见 D024）把原图复制到用户选择位置，成功 / 失败给轻量提示。
6. **壳 / 协议 / 前端改造**
   - `src/core/ipc.rs`：新增 `capture`（截图提问）、`share_screen`（共享屏幕）、`upload`（上传图片）、`save_image { session_id, index }`、`attachment_clear`（经 ai 请求透传亦可）等白名单命令及单测。
   - `src/core/protocol.rs`：子进程→壳新增上述用户动作（截图 / 上传 / 保存图片）；保持严格字段校验。
   - `src/ai/protocol.rs`：`Send` 增加可选 `attachment_id`（允许空文本仅当带图）；新增 `image_attachment` 事件与 `Sync` 的 `pending_attachment` 字段；新增 `notice` 事件（info / error / success）用于壳侧操作反馈；严格字段校验与单测。
   - `src/ai/history.rs`：Message 可选 `image` 元数据、严格键校验、图片路径辅助、删除 / 清空清理图片。
   - `src/ai/engine.rs`：待发图片（id / 尺寸 / 缩略图 / PNG 字节）内存态；send 绑定图片、写文件、清待发；build_chat_body 注入 image_url；NewChat / shutdown 清理待发；保存 / 读取原图由 `--panel` 子进程直接使用 `HistoryStore` 完成（原计划的壳侧公共方法未采用，见 D024）。
   - `src/imaging.rs`（新）：文件 / 截图字节解码（png / jpg / webp / bmp）、统一 PNG 编码、缩略图生成、尺寸与大小校验、data URL。
   - `src/capture.rs` + `src/ui/region.rs`（新）：虚拟屏幕 GDI 抓取、选区覆盖窗（分层窗口自绘：暗化背景、亮选区、虚线边框、8 把手、尺寸标签、复制 / 取消 / 确认工具条、Enter / Esc、拖动 / 缩放）。
   - `src/app.rs` / `src/events.rs` / `src/panel_child.rs`：截图延迟定时器、隐藏 / 恢复面板与悬浮球、待发附件建立与 `image_attachment` 下发、保存 / 上传对话框（在 `--panel` 子进程）；无新全局热键。
   - 前端：`lib/ai.ts`（attachment 类型与事件）、`store/ai.ts`（待发附件、发送绑定、默认「解释图片」、保存 / 截图 / 上传命令、notice toast）、`ChatView.vue`（+ 菜单三项、待发缩略图 +「解释图片 →」、用户消息图片 +「保存图片」）、`App.vue`（`__floatliteToast` / 事件接入）。
7. **图标改版**
   - 悬浮球自绘（`src/ui/orb.rs`）内白色单气泡改为双气泡（保持松石圆形与 64 逻辑像素 / 五态）；同步 `frontend/design/README.md`、相关说明与 `docs/decision-log.md`（D014 / D021 补充或新决策）。
8. **后续 issue 与测试证据**
   - 新建 `docs/issues/`：OCR / 一次性翻译 / 截图动作条后续评估；本地 ASR 与本地 LLM worker 后续评估（不在 005）。
   - 新增单测：图片校验 / 解码 / 缩略图、Message 带 image 的存取、旧历史兼容、删除清空清图、send 带 attachment_id、空文本带图默认文本、build_chat_body image_url、协议 / IPC 往返与拒绝、选区几何（尺寸 / 拖动 / 缩放 / 夹紧）。
   - 真机 release 证据：菜单、选区（把手 / 尺寸标签 / 工具条）、待发缩略图 +「解释图片 →」、发送后对话图片、重开历史显示、追问带图（本地 mock 检查请求体含 image_url）、手动保存图片、删除会话清图；`scripts/check.ps1` → `CHECK OK`；内存实测记录。

## 不做什么
- 不做 OCR 文字提取、不要一次性翻译、不要原生截图动作条（问 AI / 提取文字 / 翻译 / 复制）；这些从旧 005 需求中删除。
- 不做本地 ASR、本地 LLM worker、WGC / DXGI 抓屏（本片 GDI BitBlt，差异记录在 TROUBLESHOOTING / LOG）。
- 不做截图全局热键、不做托盘 / 悬浮球菜单截图项；不做上传文档（docx / pdf / 文本）本片只支持图片；不做多图同时待发、粘贴图片、拖拽文件（留后续 issue / 切片）。
- 不改 004 流式对话 / 历史 / 配置 / 密钥既有行为；不做 006 划词、007 搜索、008 工具调用。
- 不把图片写入日志、密钥、配置或仓库；不引入常驻新运行时。

## 验收与证据方式
| # | 验收项 | 预期 | 证据 |
|---|--------|------|------|
| 1 | 「+」菜单 | 仅输入框 + 入口；三项菜单；外部 / Esc 关闭；无全局截图热键 | release 截图 + 日志无截图热键注册 |
| 2 | 上传图片 | 对话框选 png/jpg/webp/bmp → 输入区出现缩略图 +「解释图片 →」；非法 / 超大提示 | release 截图 + 单测 |
| 3 | 截图提问 | 面板 / 悬浮球隐藏 → 全屏选区 → 8 把手 / 拖动 / 尺寸标签 / 工具条；Enter 确认、Esc 取消、复制写剪贴板且不附加；确认后恢复面板与草稿、附件进输入区 | release 截图 + 单测（选区几何）+ 剪贴板核对 |
| 4 | 共享屏幕 | 隐藏 → 全屏直接成为待发附件 → 恢复面板 | release 截图 + 日志 |
| 5 | 发送与持久化 | 点「解释图片 →」或空文本发送 → 默认「解释图片」+ 图；图片存 `history\images\<session>\`，会话 JSON 含 image 元数据；对话显示图片；重开历史仍显示 | release 截图 + 会话文件检查 + 单测 |
| 6 | 追问上下文 | 后续追问 / 重新生成请求体带该图 `image_url`（同一图不重复上传）；读图失败提示 | 本地 mock 记录请求体 + 单测 |
| 7 | 保存图片 | 对话图片「保存图片」→ 对话框 → 文件写出且可打开 | release 截图 + 文件核对 |
| 8 | 删除 / 清空 | 删除会话或清空历史一并删图片目录；旧 004 历史仍可读 | 单测 + 文件核对 |
| 9 | 图标 | 悬浮球改为双气泡；托盘 / exe 图标仍双气泡 | release 截图 + 图标提取对照 |
| 10 | 门禁与内存 | `scripts/check.ps1` 退出 0 且 `CHECK OK`；空闲 / 面板 / 截图后内存实测记录 | 门禁输出 + `mem.ps1` |

## 涉及文件
- 新增：`src/imaging.rs`、`src/capture.rs`、`src/ui/region.rs`、`docs/issues/0012-ocr-translate-actions.md`、`docs/issues/0013-local-asr-llm-worker.md`、`docs/shots/005-*.png`。
- 更新：`Cargo.toml`（image / base64 / Win32 相关 features）、`src/lib.rs`、`src/app.rs`、`src/events.rs`、`src/core/{ipc,protocol}.rs`、`src/ai/{protocol,history,engine}.rs`、`src/panel_child.rs`、`src/ui/{mod,orb}.rs`、`src/platform/win.rs`（如需）、`frontend/src/{App.vue,lib/ai.ts,store/ai.ts,components/ChatView.vue,components/Icon.vue}`、`SPEC.md`、`SLICES.md`、`LOG.md`、`TROUBLESHOOTING.md`、`docs/decision-log.md`、`frontend/design/README.md`。
- 不改：密钥存储、配置屏、006 / 007 / 008 范围。

## 风险 / 待确认
1. **GDI 抓屏**：BitBlt 不抓硬件覆盖内容（部分受保护 / HDR 窗口可能黑屏）；本片按用户确认流程实现，偏差记 TROUBLESHOOTING；后续可换 WGC。
2. **图片体积**：PNG 统一编码使照片较大，base64 后请求体随之放大（无独立请求体上限；1 MB `BODY_LIMIT_BYTES` 是响应流累计上限）；超大图片按上限提示。
3. **视觉模型兼容**：`image_url` 依赖模型 / 服务支持；不支持时显示服务错误，不自动退回。
4. **历史 JSON 体积**：缩略图 data URL 存入会话 JSON（当前统一 PNG，长边 160），列表 / 搜索会读取；后续可改为按需加载。
5. **开发模式**：`--dev-url` 下界面仍可用；截图 / 上传 / 保存走同 exe（壳 + `--panel` 子进程），不依赖 dev server。
6. **未决问题**（实现中如遇必须决策，集中在收尾回复提问并给建议）：多显示器 / 缩放边界、剪贴板格式细节、缩略图尺寸与清晰度。

## 验收记录（2026-12-18，release，2560×1600@150%，本地 mock + 隔离测试配置）

| # | 结果 | 证据 |
|---|------|------|
| 1 | 通过 | `005-menu.png` / `005-menu-esc.png` / `005-menu-outside.png`：三项菜单、外部点击 / Esc 关闭；代码核对无全局截图热键。 |
| 2 | 通过 | `005-upload-pending.png` / `005-upload-sent.png`：200×142 JPEG 上传 → 64px 缩略图 +「解释图片 →」→ 发送；非法 / 超大仅单测（`imaging::rejects_bad_uploads`），未做 UI 实拍。 |
| 3 | 通过 | `005-region.png` / `005-enter-pending.png` / `005-region-cancel.png` / `005-region-copied.png` / `005-new-selection.png` / `005-new-selection-pending.png` / `005-draft-kept.png`：选区 / 8 把手 / 拖动 / 尺寸标签 / 工具条；确认后恢复面板并保留输入草稿与待发缩略图；Esc 取消、复制写 CF_DIB 且不附加（PIL 读回 1536×960）。 |
| 4 | 通过 | `005-share-pending.png`：共享屏幕隐藏面板，抓取 2560×1600 全屏直接成为待发附件。 |
| 5 | 通过 | `005-send-reply.png` / `005-history.png`：默认「解释图片」+ 图发送；mock 请求含 image_url；`history\images\<session>\msg-0.png` 与 `msg-4.png` 存在，会话 JSON 含 image 元数据；重开会话显示图片。 |
| 6 | 通过（真机追问 + 单测） | mock 第二条请求仍含同一 image_url，不重复上传；读图缺失由 `build_chat_body` 返回「会话图片缺失，无法带图发送：…」并由单测断言；重新生成共用该路径，未单独真机回归。 |
| 7 | 通过 | `005-save-dialog.png` / `005-saved.png`：保存对话框默认 `floatlite.png`，写出文件 SHA-256 `16BDC28F…EB01F` 与历史原图一致。 |
| 8 | 通过 | 删除会话 / 清空历史后对应 JSON 与 `history\images\<session>\` 均被删除（文件核对）；单测覆盖旧历史读取 / 删除 / 清空清图。 |
| 9 | 通过 | `005-restart-orb.png` 悬浮球为双气泡；托盘 / exe 为双气泡（ISSUE-0003 提取证据）；本机无桌面快捷方式，见下。 |
| 10 | 通过 | 完整 `scripts/check.ps1` → 81 tests passed / `CHECK OK`；内存：空闲壳 WS 11.53 / Private 1.71 MB；面板打开 8 进程 WS 483.89 / Private 238.42 MB；共享屏幕截图后 WS 422.92 / Private 251.74 MB；关闭面板挂起 3 s 后 WS 408.25 / Private 250.25 MB。 |

### 实现偏差 / 未测边界
- 上传 / 保存的原生对话框及磁盘读写在 `--panel` 子进程，不在壳；壳只做 base64 传输后的解码 / 校验（D024）。
- 请求体无独立 1 MB 上限；`BODY_LIMIT_BYTES = 1 MB` 是响应流累计上限，未改动；图片大小由 16 MB 文件 / 16000 px 输入约束。
- 仅单屏 2560×1600@150% 实测；未测多显示器不同缩放、HDR / 受保护窗口（GDI BitBlt 可能黑屏），后续评估 WGC。
- 非法 / 超大上传仅单测，未做 UI 实拍；重新生成带图未单独真机回归。
- 桌面「图标」按设备上唯一候选解释为悬浮球并改为双气泡；本机没有桌面快捷方式，未新建快捷方式（如需要另做）。
- OCR / 一次性翻译 / 截图动作条、本地 ASR / LLM worker 不在本片，见 ISSUE-0012 / 0013（deferred）。

### 005 收尾（2026-12-18，ISSUE-0014 / 0015 / 0016）

| # | 结果 | 证据 |
|---|------|------|
| 11 | 通过 | `005-wrap-region-no-selection.png`：选区覆盖窗初始无自动选区，全屏暗化 + 居中提示「按住鼠标拖动框选区域 · Esc 取消」；无选区按 Enter 不触发，Esc 取消恢复面板（日志 `capture: cancelled` / `panel: shown`）。 |
| 12 | 通过 | `005-wrap-region-drag.png` / `005-wrap-region-drag.gif` / `005-wrap-region-recording-mid.png` / `005-wrap-region-recording-end.png`：拖动新建中仅显示虚线框，松手后显示 600×400 标签、8 把手与复制 / 取消 / 确认工具条；整体移动与右下把手缩放录屏 74 帧未见闪烁；确认后恢复面板并出现裁剪图待发缩略图。 |
| 13 | 通过 | 共享屏幕点击→附件送达 12:32:40.608→40.985 = 377 ms（同方案前一次 329 ms，基线 651 ms）；`bitblt 107 ms / copy 11 ms`、`grabbed 120 ms (+258)`、`encoded 56 ms`、`panel shown 54 ms`；`005-wrap-share-pending.png` 显示 2560×1600 待发缩略图。 |
| 14 | 通过 | 完整 `scripts/check.ps1` → 85 tests passed / `CHECK OK`；`src/ui/region.rs` 新增 4 个手动选区 / 命中 / 确认单测。 |
| 15 | 通过 | 回归修复（2026-12-18）：选区缩放预览与选区外暗化背景同 Y 对齐；顶部 600×300 → 600×500 只扩展选区范围，不再把源底部内容搬进选区。`005-preview-fixed-600x300.png`、`005-preview-fixed-600x500.png`；完整 `scripts/check.ps1` → 86 tests passed / `CHECK OK`。 |

收尾实现：选区初始无选区且确认 / 复制需有选区；`BackBuffer` 离屏双缓冲 + 单次整窗 BitBlt；PNG `Fast + Up` 编码；`CAPTURE_DELAY_MS=120` 并保留 `CAPTUREBLT`。
