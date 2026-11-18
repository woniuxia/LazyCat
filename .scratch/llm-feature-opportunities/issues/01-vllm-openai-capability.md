# 01 · 内网 vLLM 能力边界与 OpenAI 兼容接口事实

Type: research
Status: resolved

## Question

为候选功能标注「依赖的模型能力」提供事实基础：

1. vLLM 的 OpenAI 兼容 API 能力要点：chat/completions 流式（SSE）、JSON mode / structured output（guided_json）、function/tool calling、上下文长度控制、嵌入与多模态支持现状，以官方文档为准。
2. 「任务类型 → 模型可靠性」参考表：以可部署模型（约 7B~72B 级）为背景，评估结构化抽取、分类打标、短文改写/翻译、代码/报错解释、日志分析、配置生成（nginx/cron/正则）、自然语言转查询等任务哪些可靠、哪些需强模型、哪些不可靠。依据：模型卡、基准榜单、工程实践文章等高可信来源。

不涉及：模型选型采购、部署、硬件（用户内网已有 vLLM 服务，不归 LazyCat 管）。

## Answer

调研时间：2026-11-14。口径：vLLM 最新官方文档（docs.vllm.ai，对应 v0.12+ 行为）与 Qwen 官方博客/技术报告。注：Hugging Face 模型卡在本环境直连超时，相关数字改由官方博客与 arXiv 技术报告核实。

### 1. vLLM OpenAI 兼容 API 能力要点

**端点总览**（来源：https://docs.vllm.ai/en/latest/serving/online_serving/ 、https://docs.vllm.ai/en/latest/serving/online_serving/openai_compatible_server ）
- OpenAI 风格：`/v1/chat/completions`、`/v1/completions`、`/v1/chat/completions/batch`、`/v1/responses`（含 cancel）、`/v1/embeddings`、`/v1/audio/transcriptions`、`/v1/audio/translations`、`/v1/models`、`/v1/realtime`。
- 同服务器还提供：`/v1/rerank`、`/score`、`/classify`、`/pooling`、`/tokenize`，以及 Anthropic 风格 `/v1/messages`。
- chat 必须有 chat template："Without a chat template, the server will not be able to process chat and all chat requests will error."
- 文档明示与 OpenAI 的差异：completions 不支持 `suffix`；chat 忽略 `user` 参数；Vision 不支持 `image_url.detail`；`top_k`/`min_p` 等 vLLM 扩展参数经 `extra_body` 传入；未配置时服务端会套用 HF 仓库 `generation_config.json` 的默认采样值。

**流式（SSE）**：`stream: true` 按 OpenAI 约定返回 `delta` 增量块；reasoning 模型的 `reasoning` 字段也在流式 `delta` 中下发；新版对排队/空闲中的流式响应发送 SSE keep-alive 注释行。（来源：https://docs.vllm.ai/en/latest/features/reasoning_outputs.html 及 vLLM Serve 文档）

**JSON mode / 结构化输出**（来源：https://docs.vllm.ai/en/latest/features/structured_outputs.html ）
- 标准字段：`response_format={"type":"json_schema","json_schema":{...}}`；兼容 OpenAI beta `client.beta.chat.completions.parse()`（返回 `parsed` 对象）。
- vLLM 扩展（extra_body）：旧 `guided_json`/`guided_choice` 等参数已在 **v0.12.0 移除**，统一为 `structured_outputs`，支持 `json` / `regex` / `choice` / `grammar` / `structural_tag`。
- 后端为 xgrammar 或 guidance（服务端默认 `auto`，可 `--structured-outputs-config.backend` 覆盖）；lm-format-enforcer 自 v0.33 起弃用。不同后端正则方言不同（Rust 风格 vs Python 风格）。
- 本质边界：约束解码只保证**语法合法**，不保证语义正确；官方文档建议把 JSON schema 同时写进 prompt 以明显提升效果。
- 与推理模型同用可能失效，需 `--structured-outputs-config.enable_in_reasoning=True`。

**Function/Tool calling**（来源：https://docs.vllm.ai/en/latest/features/tool_calling.html ）
- 服务端必须 `--enable-auto-tool-choice`（文档称 mandatory）+ `--tool-call-parser <parser>`；未加载 parser 时具名 `tool_choice` 请求返回 HTTP 400。
- `tool_choice` 支持 `auto` / `required`（v0.8.3+）/ `none` / 具名函数；`required` 只保证生成"可解析"的调用，"not a high-quality one"。
- parser 与模型绑定：`hermes`（Qwen2.5/QwQ）、`qwen3_xml`、`llama3_json`、`mistral`、`glm45`/`glm47`、`deepseek_v3`/`deepseek_v31`、`openai`（gpt-oss）等。
- 并行工具调用因 parser 而异（Llama 3、Mistral 7B 不支持）；`parallel_tool_calls=false` 保证每请求最多返回 1 个工具调用。

**上下文长度控制**（来源：https://docs.vllm.ai/en/latest/configuration/engine_args.html ）
- `--max-model-len`："Model context length. If unspecified, will be automatically derived from the model config."；支持 `1k`/`25.6k` 人类可读写法；`-1`/`auto` 自动取显存能容纳的最大长度。
- 单次请求的生成长度仍由请求级 `max_tokens` 控制。

**嵌入与多模态**（来源：https://docs.vllm.ai/en/latest/models/pooling_models.html 、https://docs.vllm.ai/en/latest/features/multimodal_inputs.html ）
- `/v1/embeddings` 仅适用 embedding 模型（`--runner pooling`，通常自动检测）；另有 `/v1/rerank`、`/score`、`/classify`；文档自述 pooling 支持以便利为主，性能"not guaranteed"优于直接用 HF/SentenceTransformers。
- 多模态走 chat API：`image_url`（URL 或 base64，OpenAI Vision 格式）、`video_url`、`input_audio`/`audio_url`；支持范围取决于模型（Qwen2-VL/Qwen3-VL、LLaVA-OneVision、Ultravox、Voxtral 等）；多图上限需 `--limit-mm-per-prompt`；需模型自带 chat template。

版本注意：以上为 v0.12+ 口径；内网实际 vLLM 版本号**未确认**。旧版（≤0.11）仍用 `guided_json` 参数名，且 `/v1/responses`、batch、Anthropic 端点可能不存在，接入前应以 `vllm --version` 和实际端点探测为准。

### 2. 任务类型 → 模型可靠性参考表（7B~72B 背景）

证据基础：
- Qwen2.5 官方博客（https://qwenlm.github.io/blog/qwen2.5/ ）："significant improvements in instruction following, generating long texts (over 8K tokens), understanding structured data (e.g, tables), and generating structured outputs especially JSON"；29+ 语言；128K 上下文 / 8K 输出；"Qwen2.5 supports vllm's built-in tool calling"（需 vllm>=0.6）。
- IFEval（Qwen2.5 技术报告，https://arxiv.org/abs/2412.15115 ）：7B-Instruct ≈74.2 → 72B-Instruct ≈86.1，指令遵循随规模明显上升。
- Qwen3 官方博客（https://qwenlm.github.io/blog/qwen3/ ）：混合 thinking 模式（`/think`、`/no_think`、thinking budget）、"optimized the Qwen3 models for coding and agentic capabilities"、"Qwen3 excels in tool calling capabilities"、119 语言；"even a tiny model like Qwen3-4B can rival the performance of Qwen2.5-72B-Instruct"——代际差异显著，可靠性不能只按参数量估。
- 代码（Qwen2.5-Coder 技术报告 Table 16，https://arxiv.org/html/2409.12186 ）：HumanEval 7B 88.4 / 14B 89.6 / 32B 92.7（MBPP 83.5 / 86.2 / 90.2）；32B Aider 73.7，"performing comparably to GPT-4o"（https://qwenlm.github.io/blog/qwen2.5-coder-family/ ）。
- 结构化约束下的可靠性（dottxt 复测，Llama-3-8B-Instruct + Outlines，https://blog.dottxt.ai/say-what-you-mean.html ）：GSM8K 0.77→0.78、Last Letter 0.73→0.77、Shuffle 0.41→0.44，"structured generation is an improvement across the board"；对立论文 "Let Me Speak Freely?"（https://arxiv.org/html/2408.02442v1 ）称强格式约束使推理任务降 10~15%、**分类任务受影响较小**——争议点在 schema/提示设计，但两派对「分类对格式约束不敏感」一致。
- NL→SQL：BIRD 榜 XiYan-SQL 75.63%（Spider 89.65%，https://bird-bench.github.io ）、Snowflake Arctic-Text2SQL-R1-32B 71.83%（https://www.snowflake.com/en/blog/engineering/arctic-text2sql-r1-sql-generation-benchmark ）、GPT-4 原始基线 54.89%；Modal 实测对比：32B 精度峰值、14B 平衡、7B 最快（https://modal.com/resources/best-open-source-models-sql-generating-ai-agents ）；注意有研究指 BIRD Mini-Dev 标注错误率达 52.8%，绝对数字需谨慎解读。
- 日志分析、nginx/cron/正则配置生成：**未确认**——未找到权威公开榜单，以下判断为工程共识外推。

| 任务 | 可靠性分级（7B / 14B~32B / 72B） | 依据与边界 |
| --- | --- | --- |
| 结构化抽取（structured outputs 约束下） | 扁平简单 schema：7B 可靠；嵌套/多枚举：14B+；复杂 schema：72B 并仍需抽检 | 语法合法性由引擎保证（dottxt 证据）；字段语义正确性取决于模型与 prompt；schema 同入 prompt 是官方建议 |
| 分类打标（受控标签集） | 7B 即可用，few-shot + `choice` 约束后更稳 | 分类对格式约束不敏感（两派研究一致）；IFEval 7B 74.2 说明简单指令基本可靠 |
| 短文改写/翻译（常用语言） | 7B 可用；14B+ 质量稳定；专业术语/低资源语言需 72B 或专门模型 | Qwen2.5 29+ 语言、Qwen3 119 语言；无逐任务权威榜单（未确认） |
| 代码/报错解释（单函数、单文件粒度） | 常见报错解释 7B 可用（Qwen2.5-Coder-7B HumanEval 88.4）；跨文件/架构级解释 14B+ | HumanEval 只测生成，解释类无同口径榜单，按代码能力外推 |
| 日志分析 | 不可靠（未确认）：长上下文注意力稀释 + 领域知识依赖；建议规则/RAG 兜底 | 无权威榜单；Qwen2.5 128K 上下文可用但不等于可靠 |
| 配置生成（nginx/cron/正则） | 不可靠（未确认）：必须配语法校验回路；cron 单行 7B 可试；nginx 完整配置 14B+ 且需 lint | 无权威榜单；正则生成为已知弱项 |
| 自然语言转查询（SQL 等） | 单表简单查询 7B 可用；复杂多表 14B~32B 主力（32B 峰值）；必须带 schema 表征 + 执行校验回路 | BIRD 32B 级 71.8~75.6% vs GPT-4 基线 54.9%；榜单数字上限受标注质量争议影响 |

对功能标注的落点建议：
- 依赖「结构化输出引擎」的功能（抽取/分类/转查询的格式侧）：接口事实完备，可靠性主要取决于 schema 设计与模型档位，而非 vLLM 本身。
- 可标「7B 即可靠」：分类打标、简单扁平抽取、常用语言短文改写。
- 应标「需 14B+/强模型」：复杂嵌套抽取、跨文件代码解释、复杂 NL→查询、完整配置生成。
- 应标「不可靠/需人工或校验回路」：日志分析（建议规则+RAG 兜底）、正则生成、一切无校验回路的配置写入。
- 以上分级基于 Qwen2.5/Qwen3 系与 BIRD/dottxt 证据外推；Llama、DeepSeek 蒸馏等其他模型系未逐一核实（未确认）。
