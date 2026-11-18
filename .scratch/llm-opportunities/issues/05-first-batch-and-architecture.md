# 05 首批筛选与接入架构决策收口

> 已合并（2026-11-18）：首批筛选与架构收口并入 A 图 04/05；接入架构结论已在 [A 图 06](../../llm-feature-opportunities/issues/06-integration-surface.md)，作废。

Labels: wayfinder:grilling
Type: grilling
Status: superseded
Blocked by: 04

## Question

从「04 机会清单广度扫描」的初稿中与用户一起筛选推荐首批（top 3~5）并给出优先级理由；同时收口接入架构决策：

- 设置项组织：base URL / token / 默认模型 / 是否需要每工具模型偏好。
- token 存放：Vault 还是普通设置。
- 流式与取消语义：页面级单次操作、标签页失活时的行为（对照 CONTEXT.md 工具标签页术语）。
- 断网/服务不可达的降级 UX 口径。

产出即本地图的终点交付物：最终机会清单 + 接入架构决策记录（视情况沉淀 ADR 与 GLOSSARY 术语）。此后地图完成，实现工作另起 effort。
