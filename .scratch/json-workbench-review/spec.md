Type: grilling
Status: resolved
Labels: review

# JSON 工作台界面与交互评审

## 结论摘要

JSON 工作台（`apps/desktop/src/components/JsonWorkbenchPanel.vue`）由三个独立 tab 组成：处理与转换（`JsonProcessPanel.vue`）、JSON Schema（`JsonSchemaPanel.vue`）、数组过滤（`JsonArrayFilterPanel.vue`）。格式化是最常用场景，其余功能够用、维持现状。本次评审只读，未实施任何改动；最终确认三项"接下来的改动"，另存档一套用户后续自行处理的"就地改造"方案。

## 接下来的改动（已确认，按优先级）

### 1. Monaco 编辑器升级（处理与转换 tab）

- **做什么**：处理与转换的输入/输出文本区由裸 `el-input textarea` 换成 `MonacoPane`（`components/MonacoPane.vue`，Schema tab 已在用，本次只本地打包），获得语法高亮、行号、解析失败定位到出错行/列、文本区原生撤销/重做。
- **影响面**：`JsonProcessPanel.vue` 输入区与输出区（仅"文本"模式；"树形"模式仍是 `JsonTreeViewer`，不动）。视觉上与 Schema tab 统一。
- **关键行为变化**：JSON 解析失败时，除现有 `ElMessage.error` 外，复用或仿照 `utils/jsonSchema.ts` 的 `parseJsonErrorLocation` 从解析错误提取行列并 `focusLine(line, column)` 定位；输出区保持只读；现有复制按钮（绝对定位悬浮）需适配 Monaco 容器。
- **边界与风险**：每面板最多两个 Monaco 实例同时存活，超大 JSON 需留意初始化与编辑性能（树形模式已有体积闸门 `canEnterJsonTree`，文本模式无）；`MonacoPane` 已带 `scrollbar.alwaysConsumeMouseWheel = false`，滚动穿透无需再处理。
- **验收**：浅色主题；窄窗口（≤900px）单列布局稳定；剪贴板注入路径（`watchPendingInput → applyExternalInput`）不回归；错误定位行/列准确；撤销/重做可用；大文档输入不卡顿。

### 2. 输出「作为输入」回填按钮

- **做什么**：处理与转换输出区增加"作为输入"按钮，一键把当前输出回填到输入区，串联 格式化 → 排序 → 压缩 类链路，省去复制粘贴。
- **影响面**：`JsonProcessPanel.vue`；不改任何转换行为。
- **关键行为变化**：回填即外部换文档。输入处于"树形"模式时复用现有 `watch(input)` 闸门机制（输出是合法 JSON 则重建树并保持树形，否则自动切回文本并提示）；输出为空时按钮禁用。
- **验收**：链式操作 格式化→回填→排序→回填→压缩 全链路可用；树形模式回填合法/非法 JSON 两种路径符合预期；空输出禁用。

### 3. 输入/输出体量统计（行数 / 节点数 / 字节）

- **做什么**：输入/输出区显示行数、字节数；解析成功时显示 JSON 节点数。
- **影响面**：`JsonProcessPanel.vue` 纯前端；节点计数复用纯函数层遍历（`utils/jsonProcessTree` 或其他既有遍历），不新增 IPC/Rust。
- **边界**：空态不显示；解析失败只显示行数不显示节点数；计数随输入防抖（仿数组过滤 300ms 防抖），避免大文档每次按键全量遍历。
- **验收**：空态、解析失败、正常解析三态显示正确；大文档计数不阻塞输入。

## 挂起（用户后续单独处理）：就地改造方案存档

以下为设计树中已讨论、用户判定"后续单独处理"的方案要点，未实施、不纳入本次改动：

- **就地格式化**：点「JSON 格式化」直接将输入区内容替换为格式化结果；输出区退出格式化场景，只留给跨格式转换。用户认可该交互方向（Q5 = A）。
- **就地范围选项**：所有 JSON→JSON 操作统一就地（格式化/压缩/字段排序），输出区只放"结果不是 JSON"的内容；或仅格式化就地，其余保持现状。
- **跨格式转换去向选项**：
  - A. 保留右侧输出区（行为不变），语义收敛为"跨格式转换结果"，另加"作为输入"回填按钮；
  - B. XML→JSON 也就地回填输入（结果仍是 JSON，可继续编辑，撤销兜底），JSON→XML / JSON→YAML / YAML 格式化仍进输出区；
  - C. 全部就地 + Monaco 动态语言（输入区语言随 XML/YAML/JSON 内容切换，最激进）。
- **输出区形态选项**：无转换结果时隐藏输出区、输入区占满整行；或始终保留双栏。就地后素日空输出区，建议收起。
- **与既有能力的衔接**：原"输出树形查看"不损失——树形浏览由输入区"树形模式"（可编辑）覆盖。

## 已确认边界

- 保持"三个独立工具"定位，不做跨 tab 共享输入/输出流水线（引用 `docs/experience/architecture.md`：大而全工作台曾扩张后被移除）。
- JSON Schema、数组过滤两 tab 维持现状；剪贴板注入路径不变（`JsonWorkbenchPanel.watchPendingInput` 仍只注入"处理与转换"）。
- 本次为只读评审，未改动任何产品代码；以下未决候选暂不启用。

## 未决候选（暂不启用，后续可单独评估）

- 剪贴板注入按 tab 路由（数组过滤等 tab 也能收到注入）；
- JSON Schema 自动校验开关（编辑停止后防抖自动校验，替代手动点"校验 JSON"）；
- 数组过滤多数组路径选择（文档含多个对象数组时可切换目标，当前只认第一个）。

## 现状盘点（附录）

| Tab | 输入 | 处理 | 输出 |
|---|---|---|---|
| 处理与转换 | 纯 textarea 或可编辑 `JsonTreeViewer` | 格式化/压缩/排序、JSON↔XML、JSON↔YAML、YAML 校验 | 只读 textarea 或只读树 + 复制 |
| JSON Schema | 两个 Monaco 编辑器 | 校验、生成样例（含组合分支选择） | 错误表（可定位）+ 样例区 |
| 数组过滤 | 纯 textarea（300ms 防抖自动解析） | 只识别**第一个**对象数组，输出字段勾选投影 | 只读 textarea + 复制 |

已有能力：剪贴板智能检测注入输入、树形编辑 + 撤销重做 + 树内搜索、tab 状态跨挂载记忆（`workbenchTabState` + 各面板模块级状态）、窄窗口单列响应式、纯函数层抽离（`utils/jsonTree*`、`utils/jsonArrayFilter`）、Schema 错误可点击定位 Monaco。处理与转换的文本/树形模式不持久化（重挂载重置为文本，属预期）。