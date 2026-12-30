# CURRENT · 当前任务

> 唯一给人看的文档：只记录当前/刚验收完的任务与验收标准。状态只有“进行中”“已完成”两种。
> AI 开工读本文件与“任务”指向的文件；其余历史文档按关键字查。

- 状态：已完成
- 任务：018 + 019 · Home quick action 「翻译一下」 and unsent composer draft persistence → `SLICES/018.md`、`SLICES/019.md`
- 验收结论（2026-12-30，用户确认已在主电脑完成人工验收，全部通过）：
  - 018：首页空态显示「翻译一下」按钮；点击把 `翻译一下：` 填入输入框，不发送；已有草稿前置保留、重复点击不重复；非空会话不显示按钮。VM release 与用户主电脑人工验证均通过；证据见 `SLICES/018.md` 与 `docs/shots/019-vm-*.png`。
  - 019：未发送草稿由 Rust 壳落盘 `%LOCALAPPDATA%\FloatLite\draft.json`，随 `sync.draft` 恢复；关闭/重开（含 idle 销毁面板子进程与重启应用）后文本仍在；发送/新建会话/清空输入清空草稿，后续 sync 不覆盖正在输入的内容；日志不含草稿正文。VM release 与用户主电脑人工验证均通过；证据见 `SLICES/019.md` 与 `docs/shots/019-vm-*.png`。
  - 门禁：完整 `scripts/check.ps1`（无跳过参数）退出 0、`CHECK OK`，284 passed / 6 ignored，含 release 构建（2026-12-29）。
  - 遗留：无新增；ISSUE-0037 已删除；013c 遗留 ISSUE-0031–0033 仍 deferred；学习模式需求登记为 deferred 的 ISSUE-0036（下一轮再讨论）。
- 收口：018/019 实现已提交并推送 `origin/main`，tag `slice-018`、`slice-019`；详情与证据在 `SLICES/018.md`、`SLICES/019.md`。

## Rules

- 开工：状态改“进行中”，把“任务”和验收标准换成这一轮的内容；一个批次可包含多个 issue。
- 完成：AI 汇报并请人工验证；人工验证通过后，把状态改为“已完成”。人工明确委托 AI 验收时按委托执行并记录。
- 下一个任务：替换“任务”和验收标准，状态改回“进行中”；上一轮不归档（过程在 `LOG.md` / `SLICES/`）。
