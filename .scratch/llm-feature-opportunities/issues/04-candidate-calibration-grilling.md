# 04 · 候选场景校准与优先级 grilling

Type: grilling
Status: claimed
Blocked by: 01, 02, 03

## Question

拿 01–03 汇合出的候选功能集与用户逐个校准（HITL）：

- 真实使用场景与频率：候选是否对应用户自己的高频工作流，还是「看起来有用」。
- 与既有工具行为的关系：AI 增强的入口放在哪、默认开启还是显式触发、失败降级是否可接受。
- 凭据类边界确认：涉及凭据上下文的候选是否保留显式闸门。
- 确定进入 spec 的候选集、P0/P1/P2 排序和「不做」清单条目。

会话开始时先读 01–03 的 `## Answer` 与地图 Notes；每轮 grilling 按 frontier 全量提问，并按惯例同时调用 grilling 与 domain-modeling 技能。

## Answer

## Comments

- 2026-11-18：两份并行地图完成合并，以本地图为主线（用户确认）。三张研究 ticket 的结果先汇总成 [候选校准表](../calibration-sheet.md)：19 条分 P0/P1/P2/阻塞、5 处补齐判断、不做清单与 6 个待拍板的决定。接入面结论迁入 [06](06-integration-surface.md)，内网服务事实迁入 [07](07-vllm-service-facts.md)（唯一外部阻塞）。待用户答复 D3 日志归纳折中、D4 语义检索是否等内网事实、D5 提示词工作台不做、D6 是否现在解 07；D2 首批范围暂缓（用户先自行阅读校准表）。结论写入下方 `## Answer`。
