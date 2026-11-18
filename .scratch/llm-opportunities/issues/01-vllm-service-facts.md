# 01 摸清内网 vLLM 服务事实

> 已合并（2026-11-18）：本图以 `.scratch/llm-feature-opportunities/` 为主线合并。本 ticket 未完成，已迁至 [A 图 07](../../llm-feature-opportunities/issues/07-vllm-service-facts.md)，在那边继续；本文件留档不再维护。

Labels: wayfinder:task
Type: task
Status: superseded

## Question

内网 vLLM 服务的关键接入事实是什么？这是所有能力评估与机会筛选的事实前提：

- 端点 base URL（例如 `http://<host>:<port>/v1`）
- 是否需要认证 token；若有，token 如何发放、有效期与轮换方式
- 可用模型清单：模型名、大致参数量/系列、上下文长度
- 服务性能量级：首 token 延迟与生成速度（tokens/s）量级

完成方式：由用户提供 URL/token，或在本机可达时由会话执行最小探测（`GET /v1/models`、一次短补全请求）记录结果。解决时在 Answer 中记录全部事实，供后续 ticket 引用。
