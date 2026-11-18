# 接入大模型：功能机会探索（wayfinder map）

> **已合并（2026-11-18）**：本图整体归档，主线改为 `.scratch/llm-feature-opportunities/`。可继续的只有一件事：把 [摸清内网 vLLM 服务事实](issues/01-vllm-service-facts.md) 的答案交到 [A 图 07](../llm-feature-opportunities/issues/07-vllm-service-facts.md)。接入面结论见 [A 图 06](../llm-feature-opportunities/issues/06-integration-surface.md)，候选与排序见 [校准表](../llm-feature-opportunities/calibration-sheet.md)。不删除本目录，作历史留档。

Labels: wayfinder:map

## Destination

一份决策就绪的「接入大模型」功能机会清单：每个机会带使用场景、价值、实现成本、维护边界与优先级建议；同时锁定接入架构决策（内网 vLLM 客户端如何嵌入 LazyCat：设置、认证、流式、降级口径）。用户据此可直接挑选首批功能，另起实现 effort。

## Notes

- 领域：LazyCat，Windows 优先的离线桌面开发者工具箱（Tauri 2 + Vue 3 + TS + Rust）；领域术语见根目录 CONTEXT.md。
- 接入边界（已定）：**不依赖公网；内网 vLLM（OpenAI 兼容 API）为唯一模型后端**。AI 功能定位为 CONTEXT.md 术语中的「内网智能增强」（旧称「联网增强」，2026-11-18 统一），不属于离线核心路径；断网/离开内网时优雅降级。
- 本机推理出局（已定）：不调研、不留兜底、不进雾；Ollama / 内嵌 llama.cpp / WebView2 WebGPU 均不做。
- 优先级依据（用户确认的假设）：高频使用区为**关注事项、Todo、上线包、JSON 工作台**。
- 事实底座：约 60 个工具（apps/desktop/src/tool-registry.ts）；Rust 侧已有 hyper + hyper-rustls 客户端能力（apps/desktop/src-tauri/Cargo.toml:53-56）；全仓无任何既有 AI/LLM 代码；开发机 i5-13500H / Iris Xe / 32GB 内存（仅参考，模型不在本机跑）。
- 会话开工前读本地图与目标 ticket 全文；HITL ticket 每次调用 Skill("grilling") 与 Skill("domain-modeling")；research ticket 调用 Skill("research")。
- 一切面向用户的叙述引用 ticket 名称，不裸引编号。
- 并行地图（已合并 2026-11-18）：同主题 effort `.scratch/llm-feature-opportunities/` 为主线，本图可复用的结论（接入面）已迁入其 06，未完成的服务事实迁入其 07；本图其余 ticket 已标 superseded。

## Decisions so far

- [02 LazyCat 接入 OpenAI 兼容 API 的接入面调研](issues/02-integration-surface.md)：零新增 Rust 依赖即可接入——复用 request-forward 的 hyper 流式客户端模式与远端日志跟随的事件桥接先例；base URL/模型进 user_settings，token 进 Vault，降级直接套网络探测三态口径。

## Not yet specified

- 首批功能选定后，每个功能的具体形态、UI 与验收口径（等机会清单收敛后逐个 ticket 化或另起 effort）。
- AI 功能的统一交互形态：就地增强 vs 统一对话面板 vs 混合（依赖机会清单的形状）。
- 提示词模板的管理与复用机制（若多个工具套 LLM，模板存放、编辑与调用方式）。
- 设置页 AI 区块的 UX 细节，以及 vLLM 服务探测/健康态展示。
- vLLM 服务侧演进（模型升级、上下文扩展、多模型路由）对机会清单的返修影响。

## Out of scope

- 云 API / 公网大模型接入（用户已定：不依赖公网）。
- 本机推理兜底：Ollama、内嵌 llama.cpp、WebView2 WebGPU（用户已定：不做兜底，本地推理出局）。
- 把大模型能力纳入任何工具的离线核心路径（与 CONTEXT.md「离线核心路径」定义冲突）。
