# 0031 · 真机/VM 经代理时 read_page 超时，读页成功率与长尾不稳

- 状态：deferred（015 已交付主修；剩余大页/慢响应与慢 DNS 完整轮复测）
- 来源：013c v5 全量 + Win11 VM release 实测（2026-12-26）；用户人工对话反馈（2026-12-26）
- 关联切片：015（2026-12-27 已交付并收口；遗留下一步）
- 严重度：中

## 现象

`read_page` 在 host 评测已能成功，但成功率仍偏脆；到 Win11 VM 经 host 代理（`vm-proxy.py`）实测时，需读正文的问题多次超时或只拿到空正文，答案只能依靠 `web_search` 摘要。

## 复现 / 证据

- 环境：Win11 VM release（`C:\FloatLiteTest\floatlite-013c.exe`，deepseek-v4.1-flash-1214，web_search=true，真实网络经 host 代理）；2026-12-26 16:40–16:50。
- host v5 全量：tools 的 needs_body 5/5 调用 `read_page`，但 3/5 成功；body-02 / body-05 timeout；p95 28.10 s vs search_only 15.70 s。[v5 报告](../../eval/runs/013c/prompt-v5-full-20261226-1625.report.json)。
- VM：Python 3.13 dead batteries 题 read_page timeout；Rust 1.85.0 edition 题 `网页读取完成 added=0 total=8 chars=38 cached=false ms=13517` 后再 timeout；RFC 9114 ALPN 题 read_page timeout。三题答案都正确但只靠搜索摘要。[013c 记录](../../SLICES/013c.md)。
- 用户与 FloatLite 内智能体对话反馈：2 次 read_page 均超时（该样本看不到 host eval 的 3/5 成功）。
- 期望：需正文题的 read_page 能稳定拿到正文，阶段耗时/读数可观测；VM 行为要与 host 评测说明一致。

## 当前处理

2026-12-26 用户要求先放以后处理；本轮不改代码/不加时。根因未确认：可能是 VM 经 proxy 的网络/耗时、读页 deadline、正文抽取或页面源，不应先下结论。

## 验收 / 关闭条件

先在 VM 与 host 对同一固定 needs_body 小集各重复 ≥3 次并记录逐题阶段/耗时/read_ok/timeout；定位根因后再决定改动。要求 VM read_page 可用正文成功率达到约定阈值（至少不低于 host 当前 3/5，目标 ≥4/5）、耗时与 p95 有实测；改后无 WebView/面板残留，且不靠单纯延长预算掩盖。

## 处理记录

- 2026-12-26：013c 并入遗留，按用户决定 deferred；见 [SLICES/013c.md](../../SLICES/013c.md)。
- 2026-12-27：用户要求先找原因；开 015「先测后改」重新拾起，状态 in-progress。当前先补隐私安全的分阶段观测（入场剩余预算、系统 DNS/DoH、fetch、抽取、摘句/正文字符数、重定向/字节、缓存与失败类别），在 host 与 Win11 VM 各重复固定 needs_body 题 ≥3 次定位根因；不先改预算/提示词/抽取。详见 [SLICES/015.md](../../SLICES/015.md)。
- 2026-12-27 仪表化复测结论（VM/host 各 3 轮 5 题，证据 `eval/runs/015/`、根因详见 [SLICES/015.md](../../SLICES/015.md)）：**主因是 `resolve_host` 的同步 `to_socket_addrs` 预检不受 deadline 约束**——VM 无直连 DNS 时每次新域名首次阻塞 12.0–12.1 s 才失败，而读页入场只剩 2.8–16.7 s 共享预算；15 次读页调用中 11 次在系统 DNS 后直接撞 deadline（DoH 0 ms、hops=0、fetch 未开始），1 次 ok，3 次 fetch timeout。对照：host 系统 DNS 0–274 ms 全成功、DoH 从不触发，读页有 ok 的题 3/5、4/5、3/5；R2 body-01 中 VM 系统 DNS 13 ms 快速失败时同页读成功（DoH 251 + fetch 2303，total 2570 ms）。次因：共享 20 s 被搜索/模型轮次消耗后大页下载超时（body-02 host 三轮全 fetch timeout，VM R2/R3 也超时）；`chars=38` 只是 excerpt，不代表正文短。修复尚未实施（待用户决定）；主修方向是让系统 DNS 预检有界/可取消或改走受控 DoH，并保留公开 IP 校验；次修是读页预算/大页读取策略。
- 2026-12-27 收口：015 主修已交付（系统 DNS 预检有界 1.5 s，超时走 DoH）；VM 正常 DNS 5 题读页 3/5，慢 DNS 小测 body-01 1506 ms 后 DoH 成功、body-02 仍慢页 fetch timeout，驱动第 3 题未发出。结论：DNS 预检阻塞主因已解决并经实测；大页慢响应/慢 DNS 完整轮复测留作后续，故 0031 维持 deferred。
