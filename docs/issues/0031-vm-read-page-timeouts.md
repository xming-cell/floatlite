# 0031 · 真机/VM 经代理时 read_page 超时，读页成功率与长尾不稳

- 状态：deferred
- 来源：013c v5 全量 + Win11 VM release 实测（2026-12-26）；用户人工对话反馈（2026-12-26）
- 关联切片：013c 遗留，后续处理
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
