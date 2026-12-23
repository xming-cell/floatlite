# SPEC · 009 对话图片预览与复制/另存

> 状态：已完成（2026-12-23 收尾；tag `slice-009`）。本片是用户 2026-12-23 五项体验改进的第 2 项；范围取自 `SLICES.md` 009 行，不顺手扩片。

## 为什么

005 起对话内图片与待发送附件只有 160px 缩略图；用户无法看清原图，也不能把对话内图片复制到剪贴板或另存为其他文件（目前只有历史图片的“保存图片”）。给出与系统看图习惯一致的全屏预览：缩放、拖拽、复位、关闭，并能直接复制原图 / 另存原图。

## 做什么（只做这些）

1. 点击对话内图片（用户图片消息）或待发送附件缩略图打开面板内全屏预览遮罩；原生“保存图片”链接行为保留。
2. 预览用**原图**（历史图片读 `history/images/<session>/<file>`，待发送图由壳进程持有完整 PNG 下发），不放大 160px 缩略图；加载中/失败有明确状态。
3. 交互：滚轮以光标为中心缩放；工具栏放大/缩小按钮、百分比显示；鼠标/触摸拖拽平移；双击复位（适应窗口）；Esc 关闭；点击遮罩空白关闭；工具栏有「复制图片」「另存为」「关闭」。
4. 「复制图片」把原图写入系统剪贴板（`CF_DIB`，沿用截图复制的原生实现）；「另存为」弹出原生保存框并写 PNG；成功/失败用现有 toast（Rust `Notice`）。
5. 待发送附件变化/清除、切换会话或新建会话时自动关闭预览并清理子进程缓存。
6. 不引入常驻依赖、新进程或新运行时；复制/另存/读图仍在 `--panel` 子进程（D024）；协议与 IPC 都做白名单和字段校验。

## 不做什么

- 不改图片上传/截图/发送/历史格式，不改缩略图尺寸，不改 010 划词工具条/结果卡、011 搜索、012 工具调用。
- 不做图片编辑、旋转、按区域保存、轮播、手势库或第三方依赖；不做预览缓存落盘。
- 不改已保存图片的旧入口与保存目录记忆策略（沿用 `pick_save_png`）。

## 验收与证据方式

- TDD：先补失败单测（IPC 新命令解析/拒绝、壳↔子进程协议 round-trip/拒绝、PNG→BGRA 解码、`pending_png` 匹配）再实现；最终 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、完整 `scripts/check.ps1` 退出 0 且 `CHECK OK`。
- 前端：`pnpm --dir frontend build`（含 vue-tsc typecheck）通过；release 构建后实测。
- 交互实测（Windows 11 VM 优先；VM 不可用则 host 记录偏差）：打开历史图片与待发附件原图预览；滚轮/按钮缩放、拖拽、双击复位；Esc 与点击遮罩关闭；复制后粘贴到系统应用验证像素；另存为写出可打开 PNG；切会话/清空附件/新建会话自动关闭；关闭面板后无残留 `msedgewebview2` 与面板子进程。
- 记 `scripts/mem.ps1` 面板打开/关闭内存并与 008 基线比较；证据截图放 `docs/shots/009-*.jpg`，完成记录写入本文件、`LOG.md`、`SLICES.md`、`AGENTS.md`，并 commit + tag `slice-009`。

## 涉及文件

- Rust：`src/core/ipc.rs`、`src/core/protocol.rs`、`src/ai/protocol.rs`、`src/ai/engine.rs`、`src/imaging.rs`、`src/panel_host.rs`、`src/panel_child.rs`、`src/app.rs`、`src/capture.rs`（可能仅复用）。
- 前端：`frontend/src/components/ImagePreview.vue`（新增）、`frontend/src/components/ChatView.vue`、`frontend/src/components/Icon.vue`、`frontend/src/store/ai.ts`、`frontend/src/App.vue`、`frontend/src/env.d.ts`、`frontend/design/kit.css`（必要的共享样式）。
- 文档：`SPEC.md`、`SLICES.md`、`LOG.md`、`AGENTS.md`、`docs/shots/`、`docs/FILEMAP.md`（新增组件/模块时）。

## 风险

- 大图 (最长边 16k、16MB PNG) 在 custom protocol 传输与 base64 回传的峰值内存：预览缓存只保留当前一张，关闭/替换立即释放；不把原图放进 Vue reactive state（只存 URL / loading 状态）。
- custom protocol 的 `/image/<token>` 只对当前 token 返回 `image/png`、`Cache-Control: no-store`；token 递增，旧 token 404，避免引用泄漏。
- `--dev-url` 开发模式无法假设可注册自定义协议，回退 `data:` URL（仅开发）；release 走 custom protocol。
- 预览遮罩 `position:absolute; inset:0; z-index:8` 位于 `.panel` 内，toast（z-index 9）仍可见；Esc 需要在 capture 阶段优先于 App.vue 的全局 Esc，避免同时关面板。
- 待发图请求跨进程异步：以 `attachment_id` + 单飞 `preview_pending` 匹配，过期响应丢弃；请求失败或附件已清除时展示错误而非卡在加载中。

## 验收记录（2026-12-23）

- 门禁：新增单测后 `scripts/check.ps1` 退出 0 且输出 `CHECK OK`；**178 passed / 0 failed / 1 ignored**；`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`vue-tsc` + `vite build` 与 release 构建（33.66s）通过。修复预览 URL 后已完整复跑。
- VM 环境：Windows 11 虚拟机（2258×1360 @ 96 DPI，不是 150%），release `C:\FloatLiteTest\floatlite-009.exe`，种子会话 `009previewtest01`（900×600 网格 PNG，4,709 B；缩略图 160px）。
- 打开原图：历史消息图片与待发附件缩略图均可打开面板内全屏预览，显示 900×600 原图而非缩略图放大；加载/失败状态由组件实现，未做失败注入实测。截图 `docs/shots/009-preview.jpg`、`009-pending-preview.jpg`。
- 交互：工具栏放大到 125%（`009-zoom.jpg`）、滚轮以光标处缩放到 149%、拖拽平移（`009-drag.jpg`）、双击复位 100%；Esc 关闭预览但面板保留在对话页；点击遮罩关闭且不穿透触发下方上传（`009-closed.jpg`）。
- 复制：历史图片与待发附件点「复制图片」后，guest `[Windows.Forms.Clipboard]::GetImage()` 读到 900×600；在系统画图（Paint）Ctrl+V 粘贴为 900×600 位图（`docs/shots/009-paint-paste.jpg`），验证像素与像素尺寸。
- 另存为：历史图片保存为 `C:\FLTest\saved009.png`（4,709 B），SHA256 与源 PNG 一致（`B8DDB3BA82210F15D0A36D3963E0C68972592A36F30AB2633BD95AA26223BC3B`）；待发附件保存为 `saved010.png`（64,169 B），回读 900×600、画面一致（待发链重新 PNG 编码，字节不同）。截图 `docs/shots/009-save-dialog.jpg`、`009-saved-pending.jpg`。
- 自动关闭：待发附件预览打开时，通过 UI Automation Invoke 遮挡下的「移除图片」→ 预览自动关闭、附件清除，日志 `ipc: CloseImagePreview` + `ipc: Ai(AttachmentClear)`（`docs/shots/009-auto-close.jpg`）；预览打开时打开历史 → 预览关闭（日志 `CloseImagePreview`）。切会话/新建会话由 `loadSession` / `newChat` 的同一 `closeImagePreview()` 路径覆盖（代码级；预览遮罩会挡住会话行、且有活动会话时「新建会话」按钮禁用，未单独在 VM 触发）。
- 进程与内存：面板打开（历史含图且已挂待发附件）8 进程 / 6 个 `msedgewebview2`，WS 164.43 MB / Private 113.63 MB；关闭面板后默认 180 s 空闲销毁（日志 `panel: destroying child pid=4680 (idle timeout)`、`panel: exiting`），随后 1 个 `floatlite-009`、`webview2=0`，WS 1.86 MB / Private 4.41 MB。008 基线是 host 实测（打开 496.07/244.16 MB、关闭 14.38/2.13 MB），与 guest 不可直接比较；同 guest 006c 基线打开 323.24/94.55 MB，本片 Private 高约 19 MB 未进一步归因；没有引入常驻进程、依赖或新运行时。
- 实测中修复：WebView2 中 wry 自定义协议的实际基址是 `http://floatlite.localhost`，原实现生成 `floatlite://localhost/image/<token>` 导致图片加载失败；改为 `http://floatlite.localhost/image/<token>`，前端 `validSrc` 同步接受（已记 `TROUBLESHOOTING.md`）。`src/capture.rs` 仅复用未改。
- 证据：`docs/shots/009-preview.jpg`、`009-zoom.jpg`、`009-drag.jpg`、`009-save-dialog.jpg`、`009-closed.jpg`、`009-pending-preview.jpg`、`009-saved-pending.jpg`、`009-paint-paste.jpg`、`009-auto-close.jpg`。
