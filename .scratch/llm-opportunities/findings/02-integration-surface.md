# 02 接入面调研：内网 vLLM（OpenAI 兼容 API）在 LazyCat 的接入形态

> 已合并（2026-11-18）：随 ticket 迁至 [A 图 findings/02-integration-surface.md](../../llm-feature-opportunities/findings/02-integration-surface.md)，以那份为准；本文件留档不再维护。

对应 ticket：`.scratch/llm-opportunities/issues/02-integration-surface.md`
调研日期：2026-11-14。所有仓库引用为 `file:line`（以当前工作区为准）；外部事实来自 vLLM 官方文档，来源见文末。

---

## 0. 结论速览

1. **HTTP 客户端：不引入 reqwest/eventsource-stream**。仓库已有两条现成 HTTP 路径：hyper-util 异步流式客户端（request-forward，见 §1.1）和 ureq 3 阻塞式一次性请求（见 §1.2）。vLLM 的 SSE 流式对话用 request-forward 的 hyper 客户端模式即可，零新增依赖；`data: [DONE]` 的 SSE 解析约 30 行纯函数，不值得为此加依赖。
2. **流式桥接：复用「上线包远端日志跟随会话」的专用 Tauri 命名事件模式**（Rust `app.emit` + 前端 `listen`，见 §2）。全仓没有使用 `tauri::ipc::Channel` 的先例，保持一致性优先。
3. **配置：base URL / 默认模型放 `user_settings`（settings domain KV 存储）**，UI 在 SettingsPanel.vue 新增一个 `settings-section` 区块（见 §3）。
4. **token：进 Vault（"app" 类条目的 password 字段，AES-256 加密），不进 user_settings**。user_settings 是明文 SQLite 且会被整体导出备份，Vault 有机器侧解密先例 `resolve_server_credential` 可照抄（见 §4）。
5. **降级口径：AI 属"可选联网增强"**，服务不可达用探测结果态（success/failed/unverified 三态）呈现，不进离线核心路径、不起后台任务（见 §5）。
6. **工作量**：Rust 新增 1 个 domain 模块 + 事件常量；bridge 加 CHANNEL_MAP 条目；前端 1 个设置区块 + 1 个工具面板 + 1 个 composable。关键文件清单见 §7。

---

## 1. Rust HTTP 客户端选型

### 1.1 hyper 流式客户端（request-forward 的组织方式）——推荐用于 SSE 对话

依赖现状：`hyper 1 (+http1,server)`、`hyper-rustls 0.27`、`hyper-util 0.1 (+client,client-legacy,http1,tokio)`、`http-body-util 0.1`、`tokio 1`、`tokio-util 0.7`，见 `apps/desktop/src-tauri/Cargo.toml:53-60`；另有 `ureq 3`（`Cargo.toml:47`）。无 reqwest（确认）。

request-forward 的 HTTP 下游客户端组织（逆向代理场景，与 vLLM 客户端同构）：

- **连接器构造**：`HttpConnector`（设 1s connect timeout）+ `hyper_rustls::HttpsConnectorBuilder`（native roots、http1、https_or_http），见 `apps/desktop/src-tauri/src/tools/request_forward/http.rs:578-596`。TLS 根证书用系统 native roots：`http.rs:411-416`。
- **客户端构造**：`hyper_util::client::legacy::Client::builder(TokioExecutor::new()).build(connector)`，类型为 `Client<HttpsConnector<HttpConnector>, BoxBody<Bytes, ...>>`，见 `http.rs:405-408`（类型别名）与 `http.rs:728`。
- **请求生命周期**：构造 `Request<ProxyBody>` → `client.request(outbound)` 包在 `tokio::select!`（取消）+ `timeout(pre_response_timeout=10s)`（等响应头）里；拿到响应后 **body 是流式 `BoxBody`**，直接交给 hyper server 回写，见 `http.rs:895-946`。超时常量在 `http.rs:402-403`。
- **body 帧处理**：`http_body_util::BodyExt::map_frame` / 自定义 `poll_frame` 包装（计数、取消），见 `http.rs:1065-1094`、`http.rs:1140`。轮询 `Frame<Bytes>` 就是逐块拿 SSE 字节的位置。
- **运行时组织**：每条规则一个专用 OS 线程 + `tokio current_thread runtime`（`http.rs:620-660`），取消用 `tokio_util::sync::CancellationToken`（全仓通用模式）。

对 vLLM 的意义：**响应 body 天然是异步流**，SSE 长连接可逐帧读取；超时只施加到"连接 + 响应头"阶段，不会像全局超时那样掐断长流；取消直接复用 CancellationToken。这套代码可整体照抄。

### 1.2 ureq 3 阻塞客户端（network / 上线包健康检查）——适合一次性探测

- `network.rs:1334-1365`：`http_test` 用 `ureq::Agent::config_builder().timeout_global(...)` 发 HEAD，把"不可达"作为正常数据返回（`reachable:false` + error 字符串），见 `apps/desktop/src-tauri/src/tools/network.rs:1338-1364`。
- `release_package_runtime.rs:1637-1649`：上线包健康检查用 ureq，但**按阶段设超时**（connect/send_request/recv_response 各 5s），比全局超时更合适 LLM 探活。

ureq 3 也能读流式 body（`Response::body().as_reader()` 逐行读），在专用线程里做 SSE 理论可行；但 body 读取没有独立的空闲超时控制，且整仓没有 ureq 长流先例，取消只能靠 drop reader，语义不如 CancellationToken 明确。

### 1.3 api_mock：只是服务器，不是客户端

`api_mock.rs` 是 raw `TcpListener` + 手写 HTTP 解析的 mock **服务器**（`apps/desktop/src-tauri/src/tools/api_mock.rs:1359-1430`），没有出站 HTTP 客户端，对 vLLM 接入无复用价值，只有"SSE 分帧可手写"的佐证意义。

### 1.4 推荐

- **流式对话 / 模型列表 / 探测统一用一个新 `ai` domain 内的 hyper-util Client**：复制 request-forward 的 connector/client 构造（`http.rs:578-596`、`http.rs:728`）、超时与取消骨架（`http.rs:895-946`），在专用线程 + current_thread runtime 中运行（`http.rs:620-660` 模式）。SSE 解析写成纯函数（按 `\n\n` 分帧、`data: ` 前缀、`[DONE]` 终止），配单元测试。
- **不引入 reqwest + eventsource-stream**：reqwest 会在已有 hyper/rustls 栈上再拉一整套重复依赖，违背离线打包最小依赖约束；eventsource-stream 解决的只是几十行可测纯函数的解析问题。
- 备选：若 MVP 只做非流式对话 + 探活，ureq 按阶段超时（`release_package_runtime.rs:1638-1643` 模式）更省代码；但流式是 vLLM 的核心体验，建议直接上 hyper 路径。

---

## 2. 流式桥接先例：上线包远端日志跟随会话

这是仓库内唯一的长流 Rust→前端通道，模式完整可复用：

**Rust 侧**（`apps/desktop/src-tauri/src/tools/release_package_log_follow.rs`）：

- 专用事件名常量：`EVENT_RELEASE_PACKAGE_REMOTE_LOG = "release-package://remote-log"`，定义于 `apps/desktop/src-tauri/src/events.rs:12`，并登记进契约对账数组 `events.rs:23-42`。
- 事件出口 trait + Tauri 实现：`RemoteLogSink` / `TauriRemoteLogSink`，`app.emit(EVENT, event)` 直达渲染层，不经持久化 writer（`release_package_log_follow.rs:55-74`）。
- 会话对象：`session_id` 身份 + `CancellationToken` 停止 + 环形缓冲（容量 5000，丢弃计数）+ 空闲超时 + 专用 worker 线程，见 `release_package_log_follow.rs:14-18`、`84-137`、`151-164`、`198-288`。
- 事件种类：`started / line / dropped / stopped / error`（`release_package_log_follow.rs:20-28`），每条事件携带 `session_id` 供前端分拣。

**命令面**（经 `release_package` domain，`apps/desktop/src-tauri/src/tools/release_package.rs`）：`start_manual_session` 返回 `sessionId`（`release_package.rs:965-974`）、`log_view_cancel`（`977-984`）、`log_view_touch` 空闲续期（`986-993`）、`log_view_buffer` 回放缓冲快照（`995-1008`）。

**前端侧**：

- 事件名镜像常量：`apps/desktop/src/bridge/events.ts:27`（文件头注明被 src-tauri 契约对账测试逐行解析，`events.ts:1`）。
- composable 统一注册监听：`ensureListeners()` 内 `listen<...>(APP_EVENTS.RELEASE_PACKAGE_REMOTE_LOG, ...)`，按 `session_id`/`environment_id` 分拣、环形上限裁剪（`apps/desktop/src/composables/useReleasePackageRuntime.ts:24`、`299-332`）。
- 主动拉取缓冲快照兜底：`fetchRemoteLogBuffer()` 调 `tool:release-package:log-view-buffer`（`useReleasePackageRuntime.ts:395-407`）。

**对 AI 流式的适配结论**：同一模式直接可用——`EVENT_AI_CHAT = "ai://chat"`，事件 `started / delta / done / error`（+ 可选 `usage`），`ai_chat_start` 命令立即返回 `sessionId` 后由 worker 线程发事件，`ai_chat_stop` 以 sessionId 取消。对话会话短于日志跟随，可省略环形缓冲回放与空闲续期（MVP 不做；未确认后续是否需要断线续看）。备选方案 `tauri::ipc::Channel`（invoke 携带 per-request 通道、天然有序、无需全局广播）全仓零使用（已 grep 确认），不建议首发采用，保持架构一致性。

**注意**：新增 domain action 必须同步 `supported_actions` 与 bridge CHANNEL_MAP，契约测试强制对账（`apps/desktop/src-tauri/src/tools/contract_tests.rs:7` 的 SYNC_GUIDE）。

---

## 3. 设置机制：AI 设置区块照哪个模式做

**存储**：`user_settings(key, value)` 明文 KV 表，建表在 `apps/desktop/src-tauri/src/tools/helpers.rs:153`，读写经 `db_conn()`（`helpers.rs:679`）。settings domain 提供 `get/set/get_all/export/import...`（`apps/desktop/src-tauri/src/tools/settings.rs:9-23`），`settings_set` 为 upsert（`settings.rs:84-98`）。settings 是少数需要 AppHandle 的 domain（autostart），走 `execute_with_app` 分流（`tools/mod.rs:163-188`）。

**前端 composable**：`apps/desktop/src/composables/useSettings.ts` 是模块级 reactive 单例：`loadAll()` 启动拉全量（`useSettings.ts:34-46`）、`getSetting/getSettingJson`（`69-98`）、`setSetting/setSettingAndWait` 带持久化队列与失败回滚（`104-144`）、`setSettingJson`（`191-193`）。新增 AI 设置直接加 `ai_base_url`、`ai_default_model` 等键，零改 Rust（复用现有 settings actions）。

**UI 区块**：`apps/desktop/src/components/SettingsPanel.vue` 的区块模式为 `<section class="settings-section">` + `section-header`（图标/标题/描述）+ `setting-item`（label/desc/control），见 `SettingsPanel.vue:5-44`、`182-235`（系统集成区，开关 + disabled 联动）。两种做法：

1. 简单区块：直接内联 setting-item（照"系统集成"，`SettingsPanel.vue:182-235`）——base URL 输入框、默认模型输入框、连接测试按钮、开关。
2. 复合子组件：独立 `AiSettings.vue` 像 SpotlightSettings 一样嵌入（`SettingsPanel.vue:168-179`），适合后续扩充（温度、max_tokens 等高级参数）。**推荐做法 2**，与 Spotlight 设置的组织一致且 SettingsPanel 不会继续膨胀。

---

## 4. token 存放：Vault vs user_settings 的取舍

**两处存储的能力**：

- `user_settings`：明文 SQLite（`settings.rs:84-98`），且被"设置导出/导入"整体带出（`settings.rs:118-167` 的 settings_export 会把全部 user_settings 打进备份 JSON）——token 放这里意味着备份文件泄露即凭据泄露。
- Vault：条目表 `vault_entries`，**只加密 `password` 字段**（`SECRET_FIELD_KEY`），其余字段明文（`vault.rs:1493-1515`，设计注释 `vault.rs:1493-1497`），AES-256 + 会话密钥，主密码解锁后才能读；空闲/系统锁定策略由 vault_lock 管理（`vault.rs:1589-1608` 的 actions：status/setup/unlock/lock/get/reveal_one/create/update/delete）。

**条目类别**：Vault 现有 `app / server / database` 三类（校验在 `vault.rs:956`、`1022`）。`app` 类字段为 `url / account / password / notes`（`vault.rs:1465-1470`）——正好容纳 vLLM：url=服务地址备注、account=模型名或留空、password=Bearer token（加密）。

**机器侧解密先例（关键）**：上线包在 Rust 侧直接消费 Vault 凭据——`server_credential_metadata`（无锁可读的明文元数据，`vault.rs:342-358`）+ `resolve_server_credential`（解锁态下解密 password，会话密钥用后 zeroize，`vault.rs:394-434`），未解锁时返回错误（`release_package.rs:3987` 附近测试佐证 locked error 路径）。AI 模块照抄一个 `resolve_ai_token(conn, entry_id)` 即可。

**推荐**：

- **token 进 Vault**（"app" 条目），`user_settings` 里只存非敏感的 `ai_vault_entry_id`（指向哪条凭据）、`ai_base_url`、`ai_default_model`。取舍依据：内网 token 同样是身份凭据，Vault 提供静态加密 + 锁定态保护 + 不随设置导出泄露；代价是调用前需 Vault 处于解锁态，需在 UI 处理"Vault 未解锁 → 引导解锁"的分支（仓库已有 `EVENT_VAULT_LOCKED` 事件与 `useVaultInlineUnlock` composable，`apps/desktop/src/bridge/events.ts:29`、`apps/desktop/src/composables/useVaultInlineUnlock.ts`）。
- **兜底**：内网 vLLM 常以无鉴权方式部署（服务端未设 `--api-key`，见 §6）。未配置 vault 条目时以"无 Authorization 头"直连，token 为可选项而非必填。

---

## 5. 降级口径先例：可选联网增强怎么呈现

仓库现状里"网络可达性"全部作为**一等结果态**而非异常抛出：

1. **网络探测**（NetworkQuickProbe）：结果三态 `success / failed / unverified`，各自图标、延迟、详情、历史统计与"重测失败项"，失败是正常 UI 状态（`apps/desktop/src/components/network/NetworkQuickProbe.vue:113-162`、`175-196`）。
2. **http_test**：Rust 把不可达编码为 `reachable:false + error` 的正常返回数据（`network.rs:1357-1364`），不抛错。
3. **上线包健康检查**：部署成功后的可选探活，失败按重试节奏写入运行日志（`[健康检查] 第 x/y 次检测失败：...`，`release_package_runtime.rs:1660-1723`），不回滚部署、不阻塞主流程成败。
4. **UI 禁用态**：设置项联动禁用用 `is-disabled` class + `:disabled`（`SettingsPanel.vue:201-213`）；错误提示用 `ElMessage.error`（如 `ReleasePackagePanel.vue:2195`）。

**AI 适配口径**：AI 属"可选联网增强，不进离线核心路径"——

- 不设后台任务/自动轮询；仅在用户显式发起时出网。
- 连接测试按钮走探测三态；未配置或不可达时对话面板显示空态引导（去设置页配置/测试），而非报错弹窗刷屏。
- 流式中的失败以 `error` 事件收尾，前端内联展示错误文本 + 已生成内容保留。
- 设置项在"AI 未启用"时整块 `is-disabled` 联动（照 `SettingsPanel.vue:201-213`）。

---

## 6. vLLM / OpenAI 兼容 API 事实（官方文档）

以下为 vLLM 官方文档（2026-11 最新版）核对过的事实：

- **端点清单**（docs: online_serving）：`/v1/chat/completions`（Chat Completions，需模型带 chat template；`user` 参数被忽略）、`/v1/completions`（不支持 `suffix`）、`/v1/chat/completions/batch`、`/v1/responses`（含 id/cancel 子路径）、`/v1/embeddings`、`/v1/audio/*`、`/v1/models`（"List available models"）。另有 `/health`、`/tokenize` 等非 OpenAI 自有端点。
- **认证**（docs: security）：服务端以 `--api-key` 或环境变量 `VLLM_API_KEY` 配置**单一共享密钥**；配置后所有 `/v1/*` 端点要求 `Authorization: Bearer <key>`（纯 ASGI middleware 比对，无多用户/多 key 管理）。未配置时无鉴权。`/health`、`/metrics` 不在保护范围内。OpenAPI 规范里不回显该 scheme（vllm-project/vllm#6970）。
- **SSE 流式**（docs: chat_completion.serving、token_in_token_out）：请求体 `"stream": true` 后，响应为 OpenAI 风格 SSE——每条 `data: {ChatCompletionChunk JSON}\n\n`，增量文本在 `choices[0].delta.content`，最终一条带 `finish_reason`，流以 `data: [DONE]` 终止。`"stream_options": {"include_usage": true}` 使最后一条数据块（空 `choices: []`）携带 usage；vLLM 另有非标 `include_continuous_usage`（每块带 usage）。
- **结构化输出**（docs: structured_outputs）：当前 API（v0.12.0+）用 `response_format: {"type": "json_schema", "json_schema": {"name", "schema"}}`；旧的 `guided_json/guided_regex/...` 字段已移除，改为 `structured_outputs: {"json"|"regex"|"choice"|"grammar": ...}` 参数。后端为 xgrammar/guidance（`--structured-outputs-config.backend`）。**注意**：现行文档未列 `response_format: {"type":"json_object"}`（OpenAI 的宽松 JSON mode）——对内网老版本 vLLM 支持面未确认，接入层应把 `json_schema` 作为首选、并容忍旧版 `guided_json` 的差异。
- **版本差异风险**：内网部署的 vLLM 版本未知（未确认），`guided_*` vs `structured_outputs`、`/v1/responses` 等端点存在版本差异；MVP 只依赖最稳定的 `/v1/chat/completions`、`/v1/models`、Bearer 头与 SSE 帧（这些自早期版本即稳定）。

来源：
- https://docs.vllm.ai/en/latest/serving/online_serving.html
- https://docs.vllm.ai/en/stable/usage/security
- https://docs.vllm.ai/en/latest/api/vllm/entrypoints/openai/chat_completion/serving
- https://docs.vllm.ai/en/latest/serving/online_serving/token_in_token_out
- https://docs.vllm.ai/en/latest/features/structured_outputs.html

---

## 7. 接入方案草案（MVP）与要动的关键文件清单

### 7.1 形态总览

- **Rust**：新增 `ai` domain（工具级能力，不是后台服务）。actions：
  - `chat_start`：入参 `{baseUrl, model, messages, tokenVaultEntryId?, stream?, jsonSchema?}`；校验 + 解析 token（Vault 解锁态）→ 建 hyper 客户端 POST `/v1/chat/completions`（stream:true）→ 立即返回 `{sessionId}`；worker 线程逐帧解析 SSE，经 `app.emit(EVENT_AI_CHAT, ...)` 发 `started/delta/done/error`。
  - `chat_stop`：按 `sessionId` 取消（CancellationToken）。
  - `models`：GET `/v1/models`（Bearer 可选），返回模型 id 列表（一次性 ureq 或复用同客户端均可）。
  - `test_connection`：探测三态结果（可达/状态码/延迟/错误文本），供设置页"连接测试"。
- **Vault**：新增 `resolve_ai_token`（或通用 `resolve_app_secret`），照 `vault.rs:394-434`。
- **前端**：`useAiSettings`（设置读写 + 连接测试）、`useAiChat`（事件监听 + 会话状态机，照 `useReleasePackageRuntime.ts` 的 ensureListeners 模式）、`AiChatPanel.vue` 工具面板（注册进 tool-registry + 侧边栏）、SettingsPanel 内嵌 `AiSettings.vue`。

### 7.2 文件清单

| 操作 | 文件 | 位置依据 |
| --- | --- | --- |
| 新建 | `apps/desktop/src-tauri/src/tools/ai.rs`（domain 模块：客户端构造、SSE 纯函数解析、会话表、actions） | 照 `request_forward/http.rs:578-596,728,895-946` 与 `release_package_log_follow.rs:151-288` |
| 修改 | `apps/desktop/src-tauri/src/tools/mod.rs`：`pub mod ai;` + dispatch 臂 + `execute_with_app` 臂（需 AppHandle 发事件）+ `supported_actions` | `tools/mod.rs:64-111`、`163-188`、`113-161` |
| 修改 | `apps/desktop/src-tauri/src/events.rs`：`EVENT_AI_CHAT` 常量 + 加入 `ALL` | `events.rs:12`、`23-42` |
| 修改 | `apps/desktop/src/bridge/events.ts`：镜像 `AI_CHAT` 常量 | `bridge/events.ts:27` |
| 修改 | `apps/desktop/src/bridge/tauri.ts`：CHANNEL_MAP 增 `tool:ai:chat-start/stop/models/test-connection` | `bridge/tauri.ts:94-513` |
| 修改 | `apps/desktop/src-tauri/src/tools/vault.rs`：`resolve_ai_token`（app 类条目 password 解密） | `vault.rs:394-434`、`1465-1470` |
| 新建 | `apps/desktop/src/composables/useAiSettings.ts`（或并入 useSettings.ts） | 照 `useSettings.ts:104-144` |
| 新建 | `apps/desktop/src/composables/useAiChat.ts`（listen + 会话状态 + 增量渲染缓冲） | 照 `useReleasePackageRuntime.ts:299-332` |
| 新建 | `apps/desktop/src/components/SettingsAi.vue`（AI 设置区块：baseUrl/默认模型/vault 条目选择/连接测试） | 照 `SettingsPanel.vue:168-179`（SpotlightSettings 嵌入式）、`182-235`（开关/禁用态） |
| 修改 | `apps/desktop/src/components/SettingsPanel.vue`：插入 AI 区块 | `SettingsPanel.vue:168` 附近任一 section 间 |
| 新建 | `apps/desktop/src/components/AiChatPanel.vue`（对话面板 MVP：会话列表可后置） | 照 `ReleasePackagePanel.vue` 的事件驱动结构 |
| 修改 | `apps/desktop/src/tool-registry.ts`：`"ai-chat": defineAsyncComponent(...)` | `tool-registry.ts:7-67` |
| 修改 | `apps/desktop/src/composables/toolCatalog.ts`：侧边栏条目 | `toolCatalog.ts:9-43` |
| 新建 | `apps/desktop/src/types/ai.ts`（事件/请求/响应类型） | 照 `types/access-path-diagnostics.ts`（bridge 顶部引用模式 `tauri.ts:5-11`） |
| 测试 | Rust：SSE 解析纯函数单测、会话生命周期单测（照 `http.rs:1-170` 内嵌 tests 风格）；前端：useAiChat 状态机单测（照 `useReleasePackageRuntime.test.ts`）；契约测试自动覆盖 supported_actions↔CHANNEL_MAP | `contract_tests.rs:7` |

### 7.3 关键设计约束（来自现有不变量）

- `tool_execute` 是同步命令（`main.rs:69-98`）：长任务必须"立即返回句柄 + 事件推进度"（log-follow 模式），或另加 async 命令照 `request_forward_preflight`（`main.rs:100-110`，`tauri::async_runtime::spawn_blocking`）。`models`/`test_connection` 这类秒级一次性调用建议走 spawn_blocking，避免卡 IPC。
- 事件 payload 一律 snake_case↔camelCase 经 serde 标注（照 `release_package_log_follow.rs:32-52`）。
- 新增 channel 必须同步 bridge CHANNEL_MAP 与 `supported_actions`，否则契约测试失败（`contract_tests.rs:7`）。
- 不做自动重试风暴；错误显式返回保留上下文（链式错误格式化可照 `format_error_chain`，`http.rs:1049-1063`）。

### 7.4 未确认项

- 内网 vLLM 具体版本与是否启用 `--api-key`（影响 `guided_json` vs `structured_outputs`、token 必填性）。
- 内网是否经反向代理（路径前缀），影响 base URL 拼接规则（request-forward 的 `build_target_uri` 已处理 base path 拼接，可照抄 `http.rs:196-215`）。
- 对话历史持久化是否属于 MVP（本草案按"会话内存态、不落库"处理，如需持久化要走单独的数据字典评审）。
- 长回复场景是否需要环形缓冲回放（本草案 MVP 不做）。
