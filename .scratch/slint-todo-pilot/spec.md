Type: prototype
Labels: slint-native, c-phase-pilot

# Slint C 试点：真实 Todo 工具（持久化与恢复）

## Problem Statement

B 试点（evidence/e6）证明了真实交互工具能承载在"常驻容器槽位 + 小接口"路线上，
但 Base64 是无状态、纯同步、单字符串协议的工具。距离"原生 Slint 方向可行"的
产品决策（`.scratch/native-rust-gui-wayfinder/map.md`），还剩三个维度没有任何
证据：

1. **持久化与恢复**：LazyCat 全部真实工具都有 SQLite 数据字典；关标签即销毁
   组件、重启即丢状态的页面如何拥有持久数据，完全没有验证过。
2. **定时/后台维度的业务逻辑**：提醒、逾期、周期生成是 Todo 的核心，依赖时间
   语义（`eventAt`/`displayAt`/`completedAt` 分离）和周期性检查。
3. **复杂 CRUD 表单 + 列表页**：多字段校验、分段列表、行内编辑、错误反馈，
   远比 Base64 的双栏转换复杂。

本试点把主仓现有 Todo 工具的一个忠实子集移植进
`demos/slint-native-risk-prototype`，用与 e6 相同的方法论（预注册硬门槛、
行为基准对齐主仓、证据如实记录）回答：持久化 + 定时 + 复杂表单能否在
Slint 1.17.1 容器路线与现有小接口上承载，且不需要破坏槽位池模式。

## 背景与证据链

- e3：两条动态标签页路线崩溃，Slint 曾被判停（wayfinder issue 06）。
- e4/e5：常驻容器槽位路线通过五条硬门槛、100 次循环压测与 IME 手测。
- e6：Base64 真实工具试点通过，代价是给 `tool_builder!` 加了一个可选
  setup 钩子；未触碰槽位池、可见性切换与销毁路径。

## 试点问题（预注册）

- **Q1（持久化）**：容器页面通过 Rust 侧 SQLite 完成增删改查后，关标签重开、
  关进程重启能否无损恢复？写入路径是否需要触碰槽位池或快照机制（预期：不需要，
  状态源是 DB 而非组件实例）？
- **Q2（定时提醒）**：基于 `slint::Timer` 的周期到期检查 + 纯函数提醒调度
  （`eventAt + reminderPresets`）能否在容器页面内稳定工作？页面隐藏（切走标签）
  期间计时与触发的语义是什么？
- **Q3（复杂表单）**：多字段编辑、日期文本输入校验、分段列表、行内完成/删除
  在容器内是否顺畅；Slint std-widgets 无日期选择器的替代方案（校验型文本输入）
  是否可用？

## MVP 功能面（行为基准 = 主仓）

主仓事实源：`apps/desktop/src-tauri/src/tools/todo/`（types/items/reminders）、
`apps/desktop/src/utils/todoBuckets.ts`（分桶，测试口径对齐 `todoBuckets.test.ts`）、
`todoSchedule.ts`（提醒调度）、`docs/experience/todo.md`（时间字段语义）。

**数据模型（`todo_items`，原型私有 SQLite）：**

- `id` INTEGER PRIMARY KEY、`title` TEXT NOT NULL、`status` TEXT
  （`pending` / `in_progress` / `completed`）、`priority` TEXT（P0-P3，默认 P2）
- `event_at` TEXT NULL（本地 ISO 字符串，精确到分钟；可空 = 无日程）
- `completed_at` TEXT NULL、`created_at` / `updated_at` TEXT NOT NULL
- `PRAGMA user_version = 1` 起步，迁移机制按主仓惯例走版本号

**功能：**

1. 列表分三层：进行中（pending/in_progress，`event_at` 升序、空值靠后，
   逾期标红——逾期只面向这两态，按真实 `event_at` 判断）、最近一周已办
   （按 `completed_at` 统计）、更早已办。分桶/排序为纯函数移植，
   测试对齐主仓用例口径。
2. 新建：标题（非空校验）+ 优先级 + 事件时间（`YYYY-MM-DD HH:mm` 文本输入、
   可空、格式校验失败红色反馈、可清空且清空即存空）。年份月日按本地时间构造
   （经验规则：禁止 UTC 偏移解析）。
3. 编辑：点行进入详情表单，可改标题/状态（pending → in_progress → completed）、
   清空或修改事件时间；完成动作写真实 `completed_at`；删除需确认。
4. 提醒（应用内）：保存时按多选提醒预设（准点/5m/10m/30m/1h/1d/2d，对齐主仓
   常量）计算调度时间（纯函数，对齐 `todoSchedule` 口径）；页面挂 `slint::Timer`
   周期扫描，到期在页面内横幅提示，本会话内去重。"已通知"状态仅会话内存，
   不持久化（有意适配，记录于证据）。
5. 恢复：关标签重开从 DB 重载；进程重启后重开同页数据仍在。

## 实施阶段与硬门槛（预注册，顺序执行，每阶段可独立验收）

- **阶段 1：纯函数 + 存储层（无 UI）**
  - 新建 `src/todo_model.rs`（状态/分桶/排序/提醒调度/日期解析纯函数）与
    `src/todo_store.rs`（rusqlite CRUD + 事务边界：items 单表单语句事务）。
  - 硬门槛 T1：分桶与提醒调度测试对齐主仓 `todoBuckets.test.ts` /
    `todoSchedule` 用例口径全绿；DB 往返（写→独立连接读）+ `user_version`
    迁移测试全绿。跑红再实现（沿用 B 试点的 TDD 方式）。
- **阶段 2：页面与接线**
  - `.slint` 真实 `TodoTool` 页面替换目录第 6 项合成 `TaskListTool`
    （标题改 "Todo 清单"），保持 12 项与 `TAB_SLOTS = 12`；
    经 setup 钩子逐实例附加 CRUD 回调（沿用 e6 模式）。
  - 硬门槛 T2：交互实例上完成创建→编辑→完成→删除→关标签重开→数据仍在的
    实测；空标题/坏日期错误反馈可见。
- **阶段 3：持久化冒烟（新增第 6 条，不动既有五条语义）**
  - 新增 `--todo-persistence-smoke`：自_spawn 两阶段（首运行写标记数据并退出，
    二次运行断言数据在 + 关标签重开路径），fail-closed 风格与既有冒烟一致。
  - 硬门槛 T3：五条既有冒烟 + 新冒烟全部零退出；`--loop-smoke` 在最终构建复跑。
- **阶段 4：证据与收尾**
  - `evidence/e7-todo-persistence-pilot.md`：回答 Q1-Q3、集成摩擦（rusqlite
    bundled 编译成本、无日期选择器组件、时间语义移植成本）、与 B 试点成本对比、
    未移植部分及原因；README 补充；code-review（定点上一提交）后按约定式
    中文前缀提交。

## 待确认决策点（附推荐，实施前需确认）

- **D1 页面接入方式**：推荐**替换目录第 6 项合成 `TaskListTool`**，保持 12 槽位、
  五条既有冒烟完全不动；备选是新增第 13 项扩池（能顺带验证池扩展，但需改
  startup-smoke 的 0..12 循环，触碰"不动既有冒烟"约束）。
- **D2 提醒范围**：推荐 MVP 只做应用内横幅提醒（会话内去重）；系统级通知
  （托盘/独立窗口/通知中心）与主仓"提醒由独立窗口/统一全局通知承载"的完整
  语义留待后续阶段。
- **D3 持久化栈**：推荐 `rusqlite = "0.32"（bundled）` + `chrono = "0.4"`，
  版本对齐主仓以最大化"迁移可行性"证据价值；bundled 会引入 SQLite C 源码
  编译（需要 cc），构建时间变化如实记录为观测点。
- **D4 重启验证载体**：推荐两阶段自 spawn 冒烟（自动、可重复）；备选是只做
  交互重启验收（实现更简单但不可自动回归）。

## 非目标

- 不移植周期系列（`recurring`/`series`/实例生成）、动作绑定（action binding）、
  PM 关联（pm_link）、分类taxonomy、快速添加解析、相对日期显示、日历视图。
- 不做系统级通知、多选批量操作、拖拽排序、搜索框。
- 不接 LazyCat 数据库/用户数据/进程；DB 文件为原型私有
  （`demos/slint-native-risk-prototype/data/`，加入 gitignore）。
- 不碰虚拟化/ListView（列表规模预期数十到数百行，沿用非虚拟化模式；规模上限
  与虚拟化留作独立后续试点）。
- 不引入异步工作线程（后台维度本次只覆盖 UI 线程 Timer；线程 +
  `invoke_from_event_loop` 维度留在日志流试点提案中）。
- 不升级 Slint（保持 `=1.17.1`）、不动主仓代码、不改五条既有冒烟语义。

## 影响范围

- 仅 `demos/slint-native-risk-prototype/`：`Cargo.toml/lock`（+rusqlite、chrono）、
  `ui/main.slint`、`src/{main,workspace,todo_model,todo_store}.rs`、
  `.gitignore`（新增，排除 data/）、`README.md`、`evidence/e7-*.md`。
- 目录第 6 项合成页 `TaskListTool` 被替换后不再存在（其 ListTool 基类保留给
  Log viewer / Snippet browser）；loop-smoke 侧重的 index 2 不受影响。

## 验证清单

1. `cargo test`：分桶/排序/逾期/提醒调度/日期解析测试对齐主仓口径；
   存储层往返与迁移测试；协议映射测试（沿用 e6 模式钉住 enum 协议）。
2. 六条冒烟零退出（五条既有 + `--todo-persistence-smoke`）。
3. 交互矩阵：创建、编辑、状态流转、完成、删除（含确认）、失败反馈（空标题、
   坏日期）、关标签重开、进程重启恢复、提醒横幅触发与去重、切走标签期间
   到期后的横幅表现。
4. 视觉：浅色主题、空态、错误态、逾期标红、分段列表折叠；截图 + a11y 树，
   未做的运行时检查不宣称已验证。

## 退出条件与停止规则

- 退出：阶段 1-4 全部硬门槛通过 + 证据文档完成。
- 停止规则（沿用 e6）：若持久化或定时需求迫使破坏槽位池/小接口模式
  （例如需要中央注册表、组件外状态快照、每页多 DB 连接），停下把发现写成
  试点结论，不硬改架构。

## 交付物

- 原型内可用的 Todo 页面（MVP 功能面）+ 全部验证绿 + `evidence/e7` + README
  更新 + 验证过的提交。
- 对 wayfinder 决策的输入：Q1-Q3 的答案与成本数据（是否补充进
  `native-rust-gui-wayfinder` 由用户决定）。
