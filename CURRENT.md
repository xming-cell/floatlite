# CURRENT · 当前任务

> 开工唯一入口：只读本文件 + 它指向的文件。`LOG.md` / `TROUBLESHOOTING.md` / `docs/decision-log.md` 只按关键字查，不要整读。

- 状态：空闲
- 当前任务：无（012 已完成并合并到 main）
- 下一任务：`SLICES/013.md` · 工具调用最小集（安全只读）
- 其他未决：`docs/issues/0026-answer-format-hierarchy.md` · 回答结构层次；`docs/issues/0029-chrome-cleanup-token-placement.md` · 顶栏/底栏清理
- 切片索引：`SLICES/README.md`

## 开工 / 收工怎么改

- 开工：把“当前任务”改为 `SLICES/<编号>.md`（或 `docs/issues/<编号>.md`），“状态”改为“进行中”；切片文件补成一页纸（为什么 / 做什么 / 不做什么 / 验收与证据方式 / 涉及文件 / 风险）。
- 收工：验收证据写入该片文件，状态改“已完成”/“空闲”，把“下一任务”改为下一候选；同步 `SLICES/README.md` 与 `LOG.md`。
