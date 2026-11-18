# 06 LazyCat 接入 OpenAI 兼容 API 的接入面调研

> 迁入：原 `.scratch/llm-opportunities/issues/02-integration-surface.md`，2026-11-18 两图合并时移到本图；证据全文随迁到 [findings/02-integration-surface.md](../findings/02-integration-surface.md)。旧路径留档不再维护，以本文件为准。

Labels: wayfinder:research
Type: research
Status: resolved

## Question

在 LazyCat 现有架构下，接入内网 vLLM（OpenAI 兼容 `/v1/chat/completions` + SSE 流式）的接入面长什么样？

- Rust 侧 HTTP 客户端：用现有 hyper/hyper-rustls 直连，还是引入 reqwest？现有 request-forward、api-mock 的客户端组织方式能否复用？
- 流式桥接：SSE 从 Rust 到 Vue 的通道（Tauri event / channel）怎么做？仓库内流式先例（如上线包远端日志跟随会话）如何实现？
- 配置与认证：base URL / token / 默认模型的设置项放哪（现有设置页机制）？token 是否应进 Vault？
- 降级口径：服务不可达时的错误呈现，与「联网增强、不进离线核心路径」定位一致的做法。
- 产出：接入方案草案 + 要动的关键文件清单（file:line），供机会评估估成本用。

## Answer

接入面结论：**零新增 Rust 依赖即可完成接入**。

1. HTTP 客户端：复用 request-forward 的 hyper-util + hyper-rustls 流式客户端模式（connector/client 构造、仅限连接与响应头的超时、CancellationToken 取消），SSE 按 `data: {...}\n\n` + `[DONE]` 分帧写成纯函数；不引入 reqwest/eventsource-stream。api_mock 只是 raw TCP mock 服务器，无客户端可复用。
2. 流式桥接：照搬上线包远端日志跟随会话的「专用 Tauri 命名事件 + sessionId 分拣 + start/stop 命令」模式（Rust `app.emit`，前端 composable `listen`）；全仓无 `tauri::ipc::Channel` 先例，保持一致。
3. 配置：base URL / 默认模型进 `user_settings`（settings domain KV，useSettings.ts 现成读写），SettingsPanel.vue 新增内嵌式区块（照 SpotlightSettings 模式）。
4. token：进 Vault "app" 类条目（仅 password 字段加密），Rust 侧照 `resolve_server_credential` 写解密助手；user_settings 是明文且随设置导出泄露，不适合放凭据。未配置 token 时以无 Authorization 头直连兜底（内网 vLLM 常无鉴权）。
5. 降级：网络探测三态（success/failed/unverified）+ 可选联网不进离线核心路径的既有口径直接适用。
6. vLLM API 事实（官方文档核对）：`/v1/chat/completions`、`/v1/models`、Bearer 单共享密钥（`--api-key`/`VLLM_API_KEY`）、SSE chunk `choices[0].delta.content` 终止于 `[DONE]`、结构化输出用 `response_format: json_schema`（v0.12.0+ 起 `guided_*` 已移除）。内网版本差异标注为未确认。

完整调研（file:line 证据链、方案草案、要动的关键文件清单、MVP 约束与未确认项）见：[findings/02-integration-surface.md](../findings/02-integration-surface.md)
