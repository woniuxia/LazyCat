# 03 内网模型能力档位与任务面调研

> 已合并（2026-11-18）：本 ticket 与 A 图 01（能力边界与 OpenAI 兼容接口事实）重复且后者证据更全，作废。候选的「模型档位」标注以 [A 图 01](../../llm-feature-opportunities/issues/01-vllm-openai-capability.md) 的可靠性分级为准。

Labels: wayfinder:research
Type: research
Status: superseded
Blocked by: 01

## Question

内网 vLLM 提供的模型（由「01 摸清内网 vLLM 服务事实」给出清单）在开发者文本任务上的能力档位如何？

- 对每个可用模型：分类、抽取、改写、摘要、结构化输出（JSON mode）、代码理解、中文质量的可靠程度（结合公开 benchmark 与社区经验）。
- 哪些任务形状可放心依赖（短文本变换、信息抽取、模板化生成），哪些不可靠（长上下文、复杂推理、精确格式遵循）。
- 结合 LazyCat 工具清单（apps/desktop/src/tool-registry.ts，约 60 个工具），产出「能力 → 任务形状 → 候选工具」映射初稿，供「04 机会清单广度扫描」过滤用。
