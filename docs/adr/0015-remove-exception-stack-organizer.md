# 移除异常堆栈整理器

异常堆栈整理器的使用价值与维护成本长期倒挂：它只覆盖 JavaScript/TypeScript 与 Java 两类明确堆栈，却要长期承担约 480 行解析规则与约 870 行单文件面板的维护，加上两个专属测试文件。领域术语 `CONTEXT.md` 还把它声明为面向 JS/TS、Java、Python 和 Rust，而规格与实现都明确只有前两类，术语与能力长期不一致。决定整体移除该功能，不留隐藏入口。

代码按专属边界删除：面板、解析器、两个专属测试、`toolCatalog.ts` 的目录条目、`tool-registry.ts` 的组件映射，以及对应的两处注册断言；`components.d.ts` 由构建插件重新生成，不手改。共享的 App 标签宿主、收藏与固定标签页校验、Spotlight 工具索引、通用文件读写 IPC、`textWorkbench` 的路径辅助和 Element Plus 主题都服务其他工具，一律保留。曾考虑只下架侧边栏入口或保留解析器备用，但按 ADR-0008 与 ADR-0014 的先例，不可发现的入口并不省维护成本，否决。

文档侧删除 `CONTEXT.md` 中的「异常堆栈整理器」术语条目和专属目录 `.scratch/exception-stack-organizer/`（规格与三张工单）。共享的 `.scratch` 文档保留历史正文，仅在受影响的候选与机会条目加一句移除状态注记：`offline-fullstack-micro-tools` 的首批候选单与地图、`llm-feature-opportunities` 的地图、校准表与机会单、`llm-opportunities` 的机会扫描。曾考虑把这些提及一并抹去并改写「首批冻结为两个工具」的决定，但历史决定应按当时事实保留，否决；对应 AI 增强机会依赖已删除的工具，同样不再推进。

遗留数据处理沿用本仓既有先例，不写迁移或清理代码：`favorites`、`pinned_tabs`、`menu_visibility`、`tool_search_meta_v1` 与 `usage_daily` 中指向 `exception-stack` 的行保留，由 `isRealToolId` 过滤，不会崩；重开应用后该工具从收藏、固定标签、菜单与搜索中消失。日后若需恢复，直接取 git 历史，不留代码桩。
