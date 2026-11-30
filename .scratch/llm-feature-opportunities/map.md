# LazyCat 内网智能增强功能机会探索

Label: wayfinder:map
Effort: `.scratch/llm-feature-opportunities/`

## Destination

一份《LazyCat 内网智能增强功能机会清单》规格（`.scratch/llm-feature-opportunities/spec.md`）：按统一模板列出候选功能（使用场景与频率、依赖的模型能力、实现成本、维护边界、退出条件、可降级路径），给出 P0/P1/P2 排序和「不做」清单，可直接作为后续逐个立项的输入。spec 定稿并经用户确认即到达目的地；实现不在本图。

## Notes

- 领域：LazyCat（Tauri 2 + Vue 3 + TypeScript + Rust）离线优先开发者工具箱，40+ 微工具；工具清单见 `apps/desktop/src/composables/toolCatalog.ts`。
- 模型来源（已定）：内网 vLLM 服务，OpenAI 兼容端点。LazyCat 只做客户端端点配置；不内置推理引擎、不做模型管理、不装 Ollama。
- 数据边界（已定，硬约束）：数据不出内网；凭据/密码/密钥类（Vault、上线包 SSH 口令等）默认不自动送推理端点，需用户显式操作触发。
- 功能倾向（已定）：增强现有工具优先、新独立工具次之，清单按复用现有工具上下文的程度标注。
- 降级原则（已定）：AI 失败或端点不可达时降级到纯规则路径，离线核心路径不受影响。
- 出局项（已定）：见 Out of scope。
- 术语：「内网智能增强」已按 CONTEXT.md 既有格式沉淀（依赖内网推理服务、数据不出内网、失败可降级到纯规则路径的可选增强层）。
- 仓库事实（建图调研已确认）：仓库当前是 LLM 空白区（无任何 AI 代码、依赖或 spec）；Rust 侧已有 ureq 3 与统一 `tool_execute` 链路，未来实现大概率走 `tool:llm:*` 新工具域；架构红线反对「大而全工作台」，见 `docs/experience/architecture.md`。
- 先例：`docs/prompts/2026-07-17-access-path-diagnostics-planning-prompt.md` 曾把「强依赖本地大模型」列入首期不做；本 effort 是对该边界的重新评估。
- 技能：grilling + domain-modeling（grilling 类 ticket）；research（research 类 ticket）；prototype（如候选 UI 形态出现分歧）。
- 写入约定：research 子代理只写自己的 ticket 文件；map.md 的 Decisions so far 由主会话统一追加，避免并发写冲突。
- 并行地图（已合并 2026-11-18）：原 `.scratch/llm-opportunities/`（另一会话 2026-11-14 建）与本图重复，经 [候选校准表](calibration-sheet.md) 去重后以本图为主线合并：其接入面调研（零新增 Rust 依赖、复用 request-forward 的 hyper 流式客户端与远端日志跟随的事件桥接、base URL / 模型进 user_settings、token 进 Vault、降级套网络探测三态）已迁入 [06 接入面](issues/06-integration-surface.md)，证据全文见 [findings](findings/02-integration-surface.md)；其「摸清内网 vLLM 服务事实」未完成，迁入 [07](issues/07-vllm-service-facts.md) 作为唯一外部阻塞；其 03/04/05 与本图重复，已标 superseded，目录留档不删（原「去重前不得删除任一 effort 目录」的约定继续有效）。

## Decisions so far

- [内网 vLLM 能力边界与 OpenAI 兼容接口事实](issues/01-vllm-openai-capability.md)：兼容 SSE 流式；结构化输出统一为 `structured_outputs`（旧 `guided_json` 已废弃）且只保证语法合法；工具调用需服务端开启。任务可靠性：分类/简单抽取/常用语言改写 7B 级可靠，复杂嵌套抽取/跨文件代码解释需 14B+，日志分析与 nginx/cron/正则生成不可靠、需校验回路。
- [开发者工具集成 LLM 的功能形态扫描](issues/02-devtools-llm-patterns.md)：10 类嵌入形态；「本地/内网端点可配」已是事实标配（JetBrains、DBeaver、TablePlus、PowerToys、Raycast 等），唯一例外 Postman 云托管；解释选中/报错、提交信息生成、上下文改写最稳无移除案例；AI 生成测试/文档有收缩先例（Postman、Insomnia）。
- [LazyCat 工具面增强机会扫描](issues/03-lazycat-tool-opportunities.md)：22 条候选（18 条增强现有 + 4 条新工具）；排前高价值：上线包日志失败归纳、正则中文描述→表达式、异常堆栈非标格式识别、访问链路诊断解读；证据最强新工具机会为「文本编码与换行诊断器」（术语已沉淀、工具未建）；明确不建议：JSON 工作台 AI 增量、通用问答、SQL 方言翻译。
- 状态更新：异常堆栈整理器已移除（ADR-0015），该机会单第 3 条与校准表第 4 条不再适用；历史记录原文保留。
- [接入面调研](issues/06-integration-surface.md)（自 `llm-opportunities` 迁入）：零新增 Rust 依赖——复用 request-forward 的 hyper-util + hyper-rustls 流式客户端，流式桥接照搬上线包「远端日志跟随」的 Tauri 命名事件 + sessionId 分拣；base URL / 默认模型进 `user_settings`，token 进 Vault（`user_settings` 明文且随设置导出泄露）；未配 token 时无 Authorization 头直连；降级沿用网络探测三态。要动的关键文件清单见 [findings](findings/02-integration-surface.md) §7。

## Not yet specified

- 候选功能集合本身：三张研究 ticket 的结果已汇入 [候选校准表](calibration-sheet.md)（19 条分 P0/P1/P2/阻塞 + 5 条补齐判断 + 不做清单）。合并方式（D1）已定：以本图为主线；首批范围（D2）与 D3–D6 待用户答复后写入 [04](issues/04-candidate-calibration-grilling.md) 的 `## Answer`。
- [07 内网 vLLM 服务事实](issues/07-vllm-service-facts.md) 未完成（需用户给端点 URL、是否需 token、模型清单、上下文长度）：未解前 spec 里「依赖的模型能力」只能写区间，且语义检索两条与截图 OCR 无法定档。
- P0/P1/P2 排序方法与「不做」清单的具体条目：等候选集成形。
- spec 模板中「退出条件」「维护边界」的逐条细节：等候选集成形后按工具逐个定义。
- 是否需要候选功能的 UI 形态 prototype：等校准 grilling 暴露分歧后再决定。

## Out of scope

- 通用 AI 聊天/助手工作台：架构红线反对「大而全工作台」（API 调试台、数据库工作台曾因维护错配被移除）。
- 模型微调/训练：与「LazyCat 只做客户端」定位冲突。
- 模型管理器（下载、量化、GGUF 管理）：用户已明确内网 vLLM 已提供服务，LazyCat 不处理模型。
- 强依赖大参数模型的复杂代码生成/重构类功能：可靠性依赖模型能力上限；个别例外可进清单但须标注模型能力前提。
- 候选功能的实现与实现架构设计（`tool:llm:*` 具体设计等）：地图只到机会清单 spec，实现属后续立项。
