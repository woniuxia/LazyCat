# 07 摸清内网 vLLM 服务事实

> 迁入：原 `.scratch/llm-opportunities/issues/01-vllm-service-facts.md`，2026-11-18 两图合并时移到本图。旧路径留档不再维护，以本文件为准。
> 与本图 01 的分工：01 已查清「API 长什么样」（端点、SSE、structured outputs、tool calling 的官方口径），本 ticket 只缺「你那台服务实际跑的是什么」：端点、是否需 token、模型清单与上下文长度。

Labels: wayfinder:task
Type: task
Status: open

## Question

内网 vLLM 服务的关键接入事实是什么？这是所有能力评估与机会筛选的事实前提：

- 端点 base URL（例如 `http://<host>:<port>/v1`）
- 是否需要认证 token；若有，token 如何发放、有效期与轮换方式
- 可用模型清单：模型名、大致参数量/系列、上下文长度
- 服务性能量级：首 token 延迟与生成速度（tokens/s）量级

完成方式：由用户提供 URL/token，或在本机可达时由会话执行最小探测（`GET /v1/models`、一次短补全请求）记录结果。解决时在 Answer 中记录全部事实，供后续 ticket 引用。
