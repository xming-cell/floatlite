# ISSUES · 未解决问题与 bug

这里存放**尚未解决**的问题、bug 与已知限制。已定位的技术坑、教训和验证过的排障方法仍写在根目录 `TROUBLESHOOTING.md`；切片的结果与历史写在 `LOG.md`。

一个编号一个文件，方便引用、合并、拆分和追踪。

## 约定

- 文件名：`NNNN-短描述.md`（四位编号，按创建顺序递增，不复用）。
- 状态：`open`（未处理）/ `in-progress`（处理中）/ `deferred`（转后续切片或长期观察）。
- 每份问题至少写清：来源与日期、现象/缺口、复现或证据、期望、验收方式；根因未确认前不写确定结论。
- 问题解决并验证后直接删除对应文件并从索引移除（用户 2026-12-18 约定）；修复过程与验证记录写入 `LOG.md` / `TROUBLESHOOTING.md`。
- 代码 / 文档引用时写 `ISSUE-0001` 并链接到对应文件。
- 只在用户确认过的现象、或已有实测证据的缺口上建档；模糊的“好像有问题”先不编号，等拿到复现信息。
- 一个 bug 修复若属于某个切片，仍在该切片文件 `SLICES/<编号>.md` 中引用问题编号；本目录只做台账，不替代切片。

## 索引

| 编号 | 问题 | 状态 | 来源 | 关联切片 |
|---|---|---|---|---|
| [0001](0001-panel-open-memory.md) | 打开面板内存仍以 WebView2 为主（008 host 面板 Private 244.16–247.05 MB，未达 ≤80 MB 初始预算；按 D019/D031 视为已知代价） | open | 003 遗留；D031 复审 | 无（仅用户提出 ≤80 MB 硬指标时重开评估） |
| [0011](0011-symbolic-math-worker.md) | 通用符号计算（化简/因式分解/微积分）按需 SymPy worker 未决 | deferred | 方向讨论 2026-12-18（D020） | 013（原 012 / 原 008）/ 后续 |
| [0012](0012-ocr-screenshot-actions.md) | OCR / 截图动作条（旧 005 剩余范围；一次性翻译已由 006c 划词翻译覆盖） | deferred | 005 需求重定 2026-12-18（D020 / D024） | 005 已删除项 / 后续 |
| [0013](0013-local-asr-llm-worker.md) | 本地 ASR / 本地 LLM worker（旧 005 范围；TTS 已由 006d 实现） | deferred | 005 需求重定 2026-12-18（D024） | 005 已删除项 / 后续 |
| [0017](0017-non-image-upload-formats.md) | 文件上传后续支持文档等非图片格式 | deferred | 用户规划 2026-12-18 | 后续 |
| [0019](0019-selection-clipboard-compat.md) | 划词选区捕获的可选「兼容模式」（剪贴板）待评估；006a 已实测记事本 / Edge UIA 可用，006b 追问路径 VM 剪贴板哨兵实测不读不写，仍默认不读剪贴板 | deferred | 006a 决策 2026-12-18（D026） | 006a / 006b 后续 / 后续 |
| [0020](0020-window-pin.md) | 面板窗口固定（always-on-top / pin）开关 | deferred | 用户反馈 2026-12-18（D026） | 后续 |
| [0021](0021-overlay-quickwindow-visual.md) | 框选覆盖层与原生快窗视觉打磨（006c 工具条 / 结果卡已验收关闭） | deferred | 用户反馈 2026-12-19（D027） | 005 覆盖层 / 原生快窗 |
| [0031](0031-vm-read-page-timeouts.md) | 真机/VM 经代理时 `read_page` 超时、读页成功率与长尾不稳 | deferred | 013c v5 全量 + VM 实测；人工对话 2026-12-26 | 015 已交付；遗留大页慢响应/慢 DNS 完整轮复测 |
| [0032](0032-news-relevance-precision.md) | 时效/新闻检索结果相关性偏低（8 条中约 6 条无关技术文章） | deferred | 用户人工测试 2026-12-26（FloatLite 内智能体自述） | 013c 遗留 / 后续 |
| [0033](0033-multi-query-search-limit.md) | 多查询/并发触发联网搜索次数上限，预算与缓存隔离待复核 | deferred | 用户人工测试 2026-12-26（FloatLite 内智能体自述） | 013c 遗留 / 后续 |
| [0036](0036-english-learning-variant.md) | English-learn mode spec: default-off Settings switch; main-chat correction loop; explicit collect button on translation cards and main chat (algorithm may reject); main-chat collect target and release format pending (English) | deferred | user conversations 2026-12-27 through 2027-01-01 | none yet |
| [0038](0038-selection-card-followup-repeats-previous-panel.md) | Selection-card follow-up repeats the previous panel/conversation and nothing changes after closing/reopening the panel; documented only, not fixed yet (candidate release blocker) | open | user report 2027-01-01; clarified 2027-01-02 | none yet |

## 编号水位

- 本目录使用独立的 `ISSUE-NNNN` 四位编号，**与 `docs/decision-log.md` 的 D 编号互相独立**；新建 issue **不需要**查决策日志。
- 历史最大编号：**0038**（0022–0024 已解决并删除，不再复用）；下一个可用编号：**0039**。
- 删除已解决条目后水位不下降；新建后把本节的历史最大编号与下一个编号一起递增，并更新索引。

## 新增问题

复制 `TEMPLATE.md` 为 `NNNN-短描述.md`，填写后按上方编号水位取名并在索引表登记。

## 不在本目录的内容

- 已解决的技术坑与排查方法 → `TROUBLESHOOTING.md`。
- 产品/架构决策及其理由 → `docs/decision-log.md`。
- 当前切片要做什么 → `CURRENT.md` 指向的 `SLICES/<编号>.md`。
- 已完成切片的过程记录 → `LOG.md`。
