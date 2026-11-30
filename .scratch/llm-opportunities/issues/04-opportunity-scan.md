# 04 机会清单广度扫描

> 已合并（2026-11-18）：本 ticket 与 A 图 03（22 条候选扫描）重复；它点名而 A 图未逐条判的 5 处已补齐在 [校准表](../../llm-feature-opportunities/calibration-sheet.md) §2–§3，作废。

Labels: wayfinder:grilling
Type: grilling
Status: superseded
Blocked by: 02, 03

## Question

在接入面（02）与能力档位（03）都明确后，与用户一起对三类位置做广度扫描，产出候选机会清单初稿：

① 现有工具 AI 增强（JSON 工作台、异常堆栈整理器、text-process、naming-case、sql-entity、mybatis-helper、nginx-helper、diff、markdown、snippets、data-dictionary 等）；
  > 状态（移除后补记）：异常堆栈整理器已移除（ADR-0015），本清单中的相关候选不再适用；原文保留。
② AI-native 新工具（提示词工作台、对话/草稿类等）；
③ 全局横切能力（Spotlight AI 入口、关注事项/Todo/Inbox 智能摘要、Vault 辅助、剪贴板增强等）。

每个机会带：使用场景、价值、实现成本粗估（对照 02 的接入面）、维护边界；按用户确认的高频区（关注事项、Todo、上线包、JSON 工作台）加权排序。与用户的对话中不得替用户回答其侧偏好。
