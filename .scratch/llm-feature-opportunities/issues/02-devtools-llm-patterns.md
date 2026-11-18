# 02 · 开发者工具集成 LLM 的功能形态扫描

Type: research
Status: resolved

## Question

扫描其他开发者工具如何把 LLM 嵌入具体工具上下文（而非通用聊天台），产出「功能形态分类清单」：

- 对象：Continue.dev、JetBrains AI Assistant、Raycast AI、Obsidian 相关插件（Smart Connections / Copilot 等）、VS Code 本地化扩展、Postman / Insomnia、DBeaver、TablePlus、PowerToys 生态等离线优先或可配本地端点的工具。
- 每条形态注明：来源工具、是否可配本地/内网端点、采用广度（官方主打还是边缘功能）、有无被移除或失败的证据。
- 重点形态线索：解释选中内容/报错、自然语言转查询/配置/正则、日志与堆栈摘要、字段与命名建议、提交信息生成、上下文内改写。

不涉及：云端-only SaaS 产品的商业评测、定价分析。

## Answer

> 调研时间 2026-11-14，来源以官方文档 / 官方博客 / GitHub 仓库为主，URL 随条目；查不到的点标「未确认」。

### 1. 解释选中内容（代码 / 查询 / 文本）

- JetBrains AI Assistant：选中代码 Explain with AI，官方主打；可配本地端点（Ollama / LM Studio / 任意 OpenAI 兼容），但需手动把模型分配给具体功能。
  https://www.jetbrains.com/help/idea/explain-code-with-ai.html · https://www.jetbrains.com/help/ai-assistant/use-custom-models.html
- Continue.dev（VS Code/JetBrains 开源扩展）：explain selection 官方功能；provider=ollama + apiBase 全本地，"可接本地/自托管"即其主打。
  https://docs.continue.dev/guides/ollama-guide
- TablePlus：内置 Assistant 标签页 "write and explain queries"，可附表 schema 上下文；支持 Ollama（localhost:11434）、任意 OpenAI 兼容自托管端点、Copilot/ACP 代理；请求直连供应商、不经 TablePlus 服务器。
  https://tableplus.com/docs/llm-plugin
- DBeaver：Explain query（解释 SQL）；供应商含 OpenAI/Azure/Gemini/Ollama/Claude/Bedrock/Grok/Copilot，API base URL 可指向任意 OpenAI 兼容服务（26.3 起），支持自定义 header（内网鉴权可行）。
  https://dbeaver.com/docs/dbeaver/AI-integration-with-OpenAI
- Raycast AI：AI Commands 内置 Summarize Webpage 等；Ollama 本地模型 2025-05 v1.99.0 起官方支持 Quick AI / AI Chat / AI Commands；官方文档标注为 Pro exclusive。
  https://manual.raycast.com/ai/local-models · https://manual.raycast.com/ai/ai-commands

### 2. 报错 / 堆栈解释

- JetBrains：控制台 build error / runtime exception 处 Explain with AI（官方文档页），可走本地模型。
  https://www.jetbrains.com/help/idea/explain-code-with-ai.html
- Postman Postbot：debugging requests，分析失败请求给修复建议；无本地端点选项（云托管）。
  https://learning.postman.com/v11/docs/getting-started/basics/about-postbot
- Twinny（VS Code 扩展，~3.7k stars，MIT）：生成终端命令并诊断失败；Ollama / LM Studio / llama.cpp / 任意 OpenAI 兼容端点全本地。
  https://github.com/rjmacarthy/twinny
- DBeaver：Fix SQL errors（SQL 报错解释/修复）。
  https://dbeaver.com/docs/dbeaver/AI-integration-with-OpenAI

### 3. 自然语言 → SQL / 查询

- DBeaver AI Command：SQL 编辑器内 NL→SQL，官方主打；AI tools & MCP 需 Lite/Enterprise/Ultimate，AI Command 全版本覆盖未确认。
- TablePlus：Assistant 代写查询——只读 SELECT 直接执行，其余需点 "Approve SQL" 确认（工具内安全设计样本）；另有 MCP Server 暴露连接/库给外部 AI 工具。
  https://tableplus.com/docs/llm-plugin
- Insomnia：AI mock server，从 prompt / OpenAPI / URL 生成；AI 功能 v12（2025-11）起免费。
  https://developer.konghq.com/insomnia/ai-in-insomnia

### 4. 自然语言 → 配置 / 格式 / 正则

- PowerToys Advanced Paste：剪贴板→任意格式；非 AI 本地 JSON/Markdown 变换 + AI 自定义 prompt 变换（摘要/翻译/生成代码/改写风格）；在线 provider（OpenAI / Azure OpenAI / Mistral / Google / Azure AI Inference，可填自定义 Endpoint URL）+ 本地 provider（Foundry Local / Ollama / Phi Silica）。
  https://learn.microsoft.com/en-us/windows/powertoys/advanced-paste
- JetBrains 正则解释：仅博客/搜索摘要提及，官方帮助页未直接命中 → 作为独立内置功能的存在性未确认。
- Continue / Raycast：可经自定义 slash command、AI Commands（{selection}/{argument} 占位符）实现 NL→正则/配置，属用户自定义而非内置。

### 5. 测试 / 脚本生成

- Postman Postbot：生成并修复 API 测试脚本、响应可视化；云-only，现为 Enterprise 附加组件。
  https://learning.postman.com/v11/docs/getting-started/basics/about-postbot
- Insomnia 8.0（2023-09）主打 "AI-generated testing"；当前官方 AI 文档页已不列该形态，changelog 未见明确移除条目 → 是否移除未确认。
  https://insomnia.rest/blog/insomnia-8.0 · https://developer.konghq.com/insomnia/ai-in-insomnia

### 6. 提交信息生成

- JetBrains：提交框 AI 生成 commit message，支持自定义风格规则，官方主打。
  https://www.jetbrains.com/help/ai-assistant/ai-in-vcs-integration.html
- Continue：/commit slash command（2023 社区 issue 推动成为文档功能）。
  https://github.com/continuedev/continue/issues/1424
- Twinny：commit message + code review（working tree / branch / GitHub PR），可全本地。
  https://github.com/rjmacarthy/twinny
- Insomnia 12：Git Sync 内 AI commit message（含逻辑分组建议）；明确支持 Local LLM（.gguf 放 /Insomnia/llms/）与 LLM URL（自托管/代理端点）。
  https://developer.konghq.com/insomnia/ai-in-insomnia

### 7. 字段 / 命名 / 文档建议

- JetBrains：AI rename suggestions——重命名重构候选名加入 AI 建议（2023.2 起官方功能）；另有文档生成、PR 摘要。
  https://blog.jetbrains.com/phpstorm/2023/08/phpstorm-2023-2-is-now-available · https://www.jetbrains.com/help/ai-assistant/getting-started-with-ai-assistant.html
- DBeaver：Describe object with AI——为表/对象生成元数据描述（字段语义建议的数据库版）。
  https://dbeaver.com/docs/dbeaver/AI-integration-with-OpenAI
- Postman：自动写 API 文档（描述、参数、响应示例）。
  https://learning.postman.com/v11/docs/getting-started/basics/about-postbot

### 8. 上下文内改写（选区 / 剪贴板 / 粘贴）

- PowerToys Advanced Paste：Fix spelling and grammar（可开 Coaching mode 预览改动解释）、custom actions 保存常用 prompt、每动作可单独指定模型/供应商、附 CLI。
  https://learn.microsoft.com/en-us/windows/powertoys/advanced-paste
- Raycast Quick Fix：任意应用内热键就地改写选中文本；官方文档明说 Quick Fix 强制走 Raycast 云端并耗 credits，即使配置了本地模型（本地改写的限制样本）。
  https://manual.raycast.com/ai/ai-commands
- Obsidian Copilot（~8k stars，AGPL）：Quick Chat / Quick Ask 对选区提问并 replace/insert 回笔记；BYOK 支持本地/自托管。
  https://github.com/logancyang/obsidian-copilot
- Twinny：Ctrl+I inline edit，diff 评审、按 hunk 接受/拒绝。
  https://github.com/rjmacarthy/twinny

### 9. 本地嵌入检索 / 语义关联（本地优先最彻底的形态）

- Obsidian Smart Connections（~5.6k stars）：设备端本地 embedding，零配置无 API key，离线+移动端可用；Connections 视图 + Lookup 语义搜索。
  https://github.com/brianpetro/obsidian-smart-connections
- Obsidian Copilot：Vault QA——vault 建索引→检索片段→本地模型作答并带引用；v4 升级为混合语义检索（@vault 工具）。
  https://github.com/logancyang/obsidian-copilot
- Twinny：workspace 混合关键词+向量索引（代码库级语义检索）。
  https://github.com/rjmacarthy/twinny

### 10. Agent / Chat 面板（通用底座，受工具上下文约束）

- Cline（~71.6k stars）：多文件编辑、终端执行、Plan/Act；Ollama / LM Studio / 任意 OpenAI 兼容端点全本地可用。
  https://github.com/cline/cline
- JetBrains：官方限制——"Agents cannot use local models"，本地模型下不能调用 MCP 工具 → agent 形态与本地端点当前互斥。
  https://www.jetbrains.com/help/ai-assistant/use-custom-models.html
- Ollama 官方 VS Code 扩展：chat + 模型选择器直接选本地模型。https://ollama.com
- Continue：chat/edit/autocomplete/agent（agent 需模型支持 tool_use）。https://docs.continue.dev/guides/ollama-guide

### 移除 / 失败 / 结构调整证据

- Smart Connections：Smart Chat 从核心拆分为独立插件，v4 把高级配置移入付费 Pro 插件，许可证改 source-available——形态收缩而非彻底失败。
- Postman：Postbot 由 2023 全量功能演进为 Enterprise 附加组件（官方文档含 grandfathering 条款），主推转向 Agent Mode / MCP / 模型测试。https://learning.postman.com/docs/getting-started/basics/about-ai
- Insomnia：8.0 的 AI 生成测试/文档在当前文档不再出现；无明确移除记录（未确认）。
- JetBrains：2023–2024 付费订阅+waitlist 争议 → 2025-04-16 AI Free tier（含本地模型与无限补全），AI Assistant 与 Junie 统一订阅。https://blog.jetbrains.com/blog/2025/04/16/jetbrains-ides-go-ai
- Continue：旧 config.json 配置格式 deprecated（迁往 YAML blocks）——配置层演进。
- PowerToys Advanced Paste：2024 上线仅支持 OpenAI key → 2025-11 多供应商+本地 provider，随时间扩张而非收缩。
- Raycast：本地模型官方标 Pro exclusive（社区有"无需 Pro"的说法，未验证）；Quick Fix 不可用本地模型。

### 跨工具共性观察

1. 「本地端点可配」已是 IDE / DB / 启动器 / 笔记类工具的事实标配：JetBrains、Continue、TablePlus、DBeaver、Twinny、Cline、Insomnia、PowerToys、Raycast、Obsidian 插件全部支持 Ollama 或 OpenAI 兼容端点；例外是 Postman（云托管、无本地选项）。
2. 最稳的形态是「解释选中/报错」「提交信息生成」「上下文改写」（无移除案例）；最不稳的是「AI 生成测试/文档」（Postman 收入企业版、Insomnia 形态消失）。
3. 带副作用的功能普遍有确认门槛：TablePlus 的 Approve SQL、Cline/Continue/Twinny 的 diff 评审——只读直执行、写操作显式批准。
4. 数据库工具 AI 形态高度同构：NL→SQL + 解释查询 + 报错修复 + 对象描述（DBeaver、TablePlus）。
5. Smart Connections 证明「零配置设备端 embedding」的完全离线语义功能可行，是笔记/文档工具采用最彻底的形态。

### 未确认项

- JetBrains 正则解释作为独立内置功能的官方文档证据。
- Insomnia AI 生成测试/文档的明确移除记录。
- DBeaver AI Command 是否覆盖全部桌面版本。
- Raycast 本地模型是否真需 Pro（官方文档 vs 社区说法冲突）。
