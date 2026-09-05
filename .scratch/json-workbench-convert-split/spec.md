Type: task
Labels: ready-for-agent

# JSON 工作台转换功能拆分

## Problem Statement

JSON 工作台的"处理与转换"页签里混入了与 JSON 无关的转换功能：JSON 与 XML/YAML 的互转，以及 YAML 校验和 YAML 格式化。这些功能只是搭了同一趟车，并不属于"JSON 工作台"这个概念。后果有两个：想转 XML/YAML 的用户在工具目录里找不到直达入口（发现性差）；工具的归属与内容本质不符（概念归属混乱）。工具目录里已有"数据转换"容器承载 CSV、JavaBean、配置文件互转，转换功能放在那里语义才成立。

## Solution

把 JSON↔XML、JSON→YAML 三个转换按钮和 YAML 校验、YAML 格式化整体迁出 JSON 工作台，并入"数据转换"容器，新增"格式互转"页签。新页签提供输入编辑器、三个转换方向按钮、输出编辑器，以及独立的 YAML 校验/格式化按钮区，拥有自己独立且跨页签存活的输入输出状态。JSON 工作台保留格式化、压缩、字段排序、树形编辑，页签更名为"格式化与编辑"，不再有任何转换入口。

## User Stories

1. As a developer, I want a dedicated "格式互转" tab inside the data-convert container, so that format conversion has a home that matches its purpose.
2. As a developer, I want the conversion tab listed under the existing 数据转换 group in the tool catalog, so that I can find it where I already look for conversion tools.
3. As a developer, I want to convert JSON to XML from the conversion tab, so that I no longer need to enter the JSON workbench to get XML output.
4. As a developer, I want to convert XML to JSON from the conversion tab, so that XML payloads can be turned into inspectable JSON.
5. As a developer, I want to convert JSON to YAML from the conversion tab, so that config-style output is one click away.
6. As a developer, I want the three conversion directions available as explicit buttons, so that the direction of conversion is always unambiguous.
7. As a developer, I want to validate YAML text and see a readable success or failure message, so that I can confirm a YAML document is well-formed.
8. As a developer, I want to format YAML text into a normalized form, so that hand-edited YAML becomes consistent.
9. As a developer, I want YAML validate and format to live in the same tab as JSON→YAML conversion, so that I can convert first and then validate or beautify without switching tools.
10. As a developer, I want a dedicated input editor for the conversion tab, so that my source text is independent of the JSON workbench's input.
11. As a developer, I want the conversion output shown in a read-only output editor, so that I can inspect and copy results without mutating the source.
12. As a developer, I want to copy the conversion output, so that I can paste it into another tool or file.
13. As a developer, I want copy failures reported visibly, so that a silent clipboard failure never pretends to succeed.
14. As a developer, I want to clear the input and output, so that I can start a new conversion from a clean state.
15. As a developer, I want the conversion tab's input and output to survive switching tabs within the current run, so that tab switching does not reset my workflow.
16. As a developer, I want the conversion tab's input and output restored after leaving and reopening the tool during the same run, so that my text survives the tool tab lifecycle contract.
17. As a developer, I do not want conversion state shared with the JSON workbench, so that each tool keeps a single, predictable source of truth for its own input.
18. As a developer, I want a failed conversion to show an explicit error and preserve my input text, so that I can fix the source without losing work.
19. As a developer, I want a failed conversion to leave the previous output clearly stale or cleared rather than implying success, so that I never mistake old output for the result of my current input.
20. As a developer, I want invalid JSON input to JSON→XML or JSON→YAML to produce a readable error, so that I know the failure is on the input side.
21. As a developer, I want conversion to remain fully offline via the existing local conversion backend, so that the offline core path of the tool is preserved.
22. As a developer, I want the conversion tab to keep working in narrow windows, so that the layout stays usable without horizontal scrolling of the page.
23. As a developer, I want the JSON workbench processing tab renamed to 格式化与编辑, so that the tab name no longer promises conversions it does not contain.
24. As a developer, I want the JSON workbench tool description to stop mentioning conversion, so that the catalog entry matches what the tool actually does.
25. As a developer, I want the data-convert tool description to mention XML/YAML interconversion, so that the catalog entry surfaces the new capability.
26. As a developer, I want the JSON workbench to keep formatting, minify, key sorting, tree editing, schema validation, and array filtering exactly as before, so that the split does not regress existing JSON workflows.
27. As a developer, I want no leftover conversion buttons or hidden entry points in the JSON workbench, so that there is exactly one entry point per capability.
28. As a developer, I want the JSON 输入文档 glossary term scoped to the JSON workbench's own workflows, so that the domain language stays consistent after the split.

## Implementation Decisions

- 新增一个"格式互转"面板组件，作为数据转换容器的第四个页签。面板只负责输入编排与展示，转换语义完全依赖既有本地转换通道，Rust 侧零改动。
- 面板布局沿用同容器相邻页签的简化风格：单个输入编辑器 + 三个转换方向按钮 + 只读输出编辑器，外加独立的 YAML 校验/格式化按钮区。不引入树形模式、节点统计和错误定位，输出常为非 JSON 文本，这些能力留在 JSON 工作台。
- 转换调用沿用现有 IPC action：JSON→XML、XML→JSON、JSON→YAML、YAML 校验、YAML 格式化共五个通道，通道名与 payload 结构不变。
- 面板持有模块级 input/output 状态并沿用现有工具标签页状态保留契约：运行期内页签失活与重开不丢内容，不跨应用重启持久化，不写入设置存储。
- 输入是唯一事实源：任何转换失败都显式反馈（message 提示）且不改动输入文本；失败后不得让旧输出看起来像新输入的结果。YAML 校验/格式化同理。
- JSON 工作台处理页签删除五个转换按钮及其 IPC 包装代码，页签更名为"格式化与编辑"；格式化、压缩、字段排序、树形编辑、Schema、数组过滤一律不动。
- 工具目录描述同步：JSON 工作台描述去掉"转换"，数据转换描述补充 XML/YAML 互转能力。
- 术语与文档随代码同批更新：CONTEXT.md 中"JSON 输入文档"边界收窄至 JSON 工作台自身工作流，补"格式互转"词条；经验文档沉淀"工具归属按内容本质而非宿主便利"的判断。不建 ADR（决策可逆、非惊人、属常规归属调整）。
- 不留旧入口或跳转提示；输入状态不跨工具共享；不做批量转换、JSON→CSV、双向 YAML→JSON 等新能力，本次仅迁移既有功能。

## Testing Decisions

- 只测外部行为：通过组件行为接缝断言用户可见结果（按钮触发的通道与 payload、输出回显、错误提示、状态存活），不测组件内部状态字段或实现细节。
- 接缝唯一且全部复用现有模式：挂载面板组件，mock 桥接层的工具调用函数与消息提示，编辑器替身为 textarea——与现有 JSON 处理面板行为测试和同容器 CSV 页签测试完全同款。
- 新面板测试覆盖：三个转换方向的调用与结果回显、YAML 校验成功/失败反馈、YAML 格式化、失败时输入保留、清空与复制。
- 既有测试同步：JSON 处理面板行为测试迁出转换用例并断言转换入口已移除；JSON 工作台容器行为测试确认页签更名后状态保留不回归；工具目录测试覆盖两处描述变更与容器新页签。
- 不测 Rust 转换实现（已有测试覆盖且本次未改动）、Monaco 内部行为与纯样式。

## Out of Scope

- 不新增任何转换能力（JSON→CSV、YAML→JSON、TOML 等均不做）。
- 不改 Rust 转换实现、IPC 通道与 payload 结构。
- 不改 JSON 工作台的格式化/压缩/排序/树形/Schema/数组过滤行为。
- 不做跨工具输入共享、剪贴板建议路由到新面板。
- 不建 ADR，不做工具目录分组或导航结构调整。

## Further Notes

- 动机经确认是概念归属与发现性 (a)+(c)，不是面板臃肿；因此新面板刻意取简化形态而非整体搬运。
- YAML 校验/格式化按内容本质归为转换页签的一部分，不进配置文件互转页签，理由是与 JSON→YAML 转换共享使用路径。
- 验收除定向测试外需覆盖：新页签创建、转换、校验、复制、清空、失败反馈、页签切换与重开后的状态恢复，以及 JSON 工作台旧路径无残留入口。
