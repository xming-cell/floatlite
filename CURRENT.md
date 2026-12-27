# CURRENT · 当前任务

> 唯一给人看的文档：只记录当前/刚验收完的任务与验收标准。状态只有“进行中”“已完成”两种。
> AI 开工读本文件与“任务”指向的文件；其余历史文档按关键字查。

- 状态：已完成
- 任务：017 · 打开历史对话/历史列表时自动弹出划词助手（ISSUE-0035） → `SLICES/017.md`
- 验收结论（2026-12-27，用户确认验收；实现提交 318021c，tag `slice-017`）：
  - 根因：全局鼠标钩子对面板内点击也调度划词捕获；`capture_at` 的 FocusedElement 候选把覆盖整个面板的 WebView2 Document 残留选区误当新划词；FloatLite 壳/面板自身窗口未排除。
  - 修复：LeftDown/LeftUp 跳过落在同进程窗口或根窗口类 `FloatLitePanel`（点击命中 msedgewebview2 子窗口，先取 root）的点击；从自身窗口起手拖到外面松手也不捕获；面板类名抽成共用常量；新增自身窗口判定单测。
  - 实测：Win11 VM release：点历史入口、点历史对话＋再 3 轮（历史图标→不同历史对话）均无工具条/结果卡、日志无 `selection: captured`；记事本拖选→工具条→翻译结果卡→追问中文「你好」回归通过；截图 `docs/shots/017-vm-before-history-toolbar.png`、`017-vm-after-history-list.png`、`017-vm-after-history-conversation.png`。
  - 门禁：完整 `scripts/check.ps1` 第二次运行退出 0、`CHECK OK`（278 passed / 6 ignored，含 release 构建）；第一次运行仅已知偶发 `ai::http::tests::maps_connection_failure` 超时（单跑通过）。
  - 遗留：无新增；013c 遗留 ISSUE-0031–0033 仍 deferred。
- 收口：实现提交 318021c 已推送 origin/main；tag `slice-017`；ISSUE-0035 已删除；详情与证据在 `SLICES/017.md`。

## 规则

- 开工：状态改“进行中”，把“任务”和验收标准换成这一轮的内容；一个批次可包含多个 issue。
- 完成：AI 汇报并请人工验证；人工验证通过后，把状态改为“已完成”。人工明确委托 AI 验收时按委托执行并记录。
- 下一个任务：替换“任务”和验收标准，状态改回“进行中”；上一轮不归档（过程在 `LOG.md` / `SLICES/`）。
