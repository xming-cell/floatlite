# 0009 · 生成完成且面板空闲销毁后重开显示「新会话」空态

- 状态：open
- 来源：004 实测（2026-12-18）
- 关联切片：004b / 后续
- 严重度：中

## 现象

长流生成中隐藏面板并等待空闲销毁；壳内生成继续并落库。生成完成后再打开面板，显示「新会话」空态，不自动恢复刚完成的会话；完整结果仍可在历史中找到。生成进行中重开则能恢复流式会话。

## 复现 / 证据

- 环境：2026-12-18，release，2560×1600@144DPI，`--panel-idle-seconds 10`，本地 mock SSE（长流 60 段、每 0.35 s）。
- 步骤与结果：
  - 13:30:40 发送「隐藏测试：销毁后继续长流」，约 1 s 后 Ctrl+Shift+Space 隐藏；
  - 13:30:54 日志 `panel: destroying child pid=2744 (idle timeout)`；此时 history 中 assistant 仍为 streaming（1972 chars），mock 未完成；
  - 13:31:01 mock 记录 `LONG STREAM DONE`，history 转 done（2040 chars）；
  - 13:31:16 重开面板显示「新会话」空态；历史屏可打开该已完成会话。
- 对比：第三轮生成进行中隐藏、销毁 panel（pid=21580）后立即重开，可恢复流式「生成中」（第 49–60 段，`docs/shots/004-idle-reopen-while-streaming.png`），随后完成（`docs/shots/004-idle-reopen-streaming-done.png`）。
- 相关代码（当前实现）：`src/ai/engine.rs:166-193` 的 `sync_event` 只返回 `self.active` 对应的会话；`:112-141` 的 `WorkerEvent::Finished` 在处理 Done / Error / Interrupted 时 `take()` 清空 active；`frontend/src/store/ai.ts:162-203` 的 `applySync` 仅在壳返回 `active_session` 时恢复会话。因此生成完成后再 Sync（面板销毁重开）没有活动会话，前端保持新会话空态。
- 期望：待确认——可接受「完成后重开为新会话、历史可查」，或应恢复刚完成 / 上次活动会话；若恢复，还需明确新建会话后重开是否仍回到旧会话。

## 当前处理

- 004 暂不改代码：与 Q5「隐藏 / 关闭面板后继续生成并落库」一致，且生成中恢复已验证。
- 2026-12-18 用户要求：作为问题保留在台账中，本对话（上下文已过长）不修改实现，留后续处理。
- 若后续实现恢复，需要：壳侧记录「上次会话 / 最后完成会话」并在 Sync 返回；前端 `applySync` 区分 streaming/stopping 与 done/idle，避免把已完成会话当作 active 而阻塞发送、删除与清空（见 `frontend/src/store/ai.ts:230-257`、`:626-656`）。
- 历史文件位置：`%LOCALAPPDATA%\FloatLite\history\<session-id>.json`；完成态仍可读。

## 验收 / 关闭条件

- 明确产品期望并实现；实测「长流 → 隐藏 → 空闲销毁 → 生成完成 → 重开」符合期望；生成中重开、历史打开、新建会话、删除 / 清空不回归；`scripts/check.ps1` 输出 `CHECK OK`。

## 处理记录

- 2026-12-18：004 验收时发现并建档；记录实测时序、代码位置与待确认语义。
- 2026-12-18：用户确认保留为问题项，不在当前长对话中修改；状态保持 `open`，待后续明确产品期望后处理。
