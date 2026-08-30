# E7 result: todo persistence pilot — SQLite + timer + complex form on the container route

Status: passed on 2026-08-30. 目录第 6 项从合成 `TaskListTool` 替换为真实
`TodoTool`（"Todo 清单"）后，57 个单元测试通过，六条冒烟零退出，持久化与
提醒调度在容器页面内完整承载。写入路径未触碰槽位池、可见性切换与销毁路径；
本次唯一接口扩展是 `tool_builder!` 第 5 个可选参数（冒烟钩子工厂）与
`ToolView`/`MainWindow` 上的冒烟专用桥（默认 no-op，测试专用）。

## Environment

同 E4-E6：Windows 10 Pro build 26200（Sangfor VDI 会话内），Rust 1.93.1，
Slint / slint-build 锁定 `=1.17.1` 未动，独立原型（无 LazyCat 进程、数据库或
用户数据）。本次新增两个 crates.io 依赖（版本对齐主仓以保留迁移证据价值）：

- `rusqlite = { version = "0.32", features = ["bundled"] }`（锁定 0.32.1，
  与主仓 `apps/desktop/src-tauri/Cargo.toml` 同版本）：原型私有 SQLite。
  bundled 特性引入 SQLite C 源码编译（经 cc）；实测
  `cargo clean -p libsqlite3-sys -p rusqlite` 后全量重构建 8.9s
  （debug profile，cc 单文件编译，一次性成本，增量构建不受影响）；
  首次依赖拉取 + 编译的一次性总时长未单独计时；
- `chrono = "0.4"`（解析 0.4.44，与主仓锁版本一致）：本地时间语义。

## Q1-Q3 回答（预注册问题）

**Q1（持久化）：可行，且完全不需要触碰槽位池/快照机制。**
数据事实源是原型私有 SQLite 文件（`data/todo.db`，gitignore；`SLINT_TODO_DB`
环境变量可覆盖，冒烟用独立标记库）。页面在 setup 钩子内打开自己的连接：
打开工具 → factory 创建组件 → todo_setup 开连接、建模型、起扫描；关标签 →
组件树销毁，回调闭包持有的 `Rc` 归零，连接随之关闭。同一工具同时最多一个
实例（workspace 按工具索引去重），因此任一时刻至多一条活动连接，不构成
"每页多连接"的停止规则信号。关标签重开（新组件实例从 DB 重载）与进程重启
（两阶段自 spawn 冒烟）均验证无损恢复。

**Q2（定时提醒）：`slint::Timer` 周期扫描在容器页面内稳定工作。**
采用 single_shot 重排链（每 5s 扫描 DB、计算 `event_at - 提前量 <= now` 的
预设、写入页面横幅属性、以 `(item_id, preset)` 会话内去重）。语义结论：

- 页面隐藏（切走标签）期间组件常驻、Timer 继续触发——Rust 侧定时器不依赖
  组件可见性；到期提醒写入属性，切回时横幅在（Slint 对隐藏组件的属性写入
  正常）。
- 页面销毁后 weak upgrade 失败，扫描链自然终止，无泄漏、无悬挂回调。
- "已通知"状态仅会话内存，不持久化（spec 有意适配）：重开页面即重置去重，
  仍到期的事项会再次横幅提示一次。
- 已完成事项不参与提醒（对齐主仓完成时清理提醒事件的语义）。

**Q3（复杂表单）：顺畅，校验型文本输入可替代日期选择器。**
多字段编辑（标题/状态/优先级/事件时间/提醒多选）+ 非空与日期校验（Rust 回调
返回错误文案，页面红字显示）+ 三段列表（进行中/最近一周已办/更早已办，含
计数与折叠）+ 行内完成/删除（删除两步确认）全部承载。std-widgets 无日期
选择器的替代方案成立：`YYYY-MM-DD HH:mm` 文本输入 + chrono 严格日历校验
（对齐主仓 `combineDateTimeParts` 的正则口径：4-2-2 日期、H:MM/HH:MM 时间、
拒绝 2026-02-30 等不存在日期）。

## 平台发现（本次最重要的观测）

**动态树物化由输入事件/渲染帧驱动，冒烟进程必须显式"泵"。**
Slint 1.17.1 中 `ComponentContainer` 的内嵌组件实例化与页面内 `if`/`for`
动态树的物化/去物化由 `ensure_tree_instantiated` 统一驱动（源码
`window.rs`：`process_mouse_input` / `process_key_input` 前置调用、
`draw_contents` 渲染前调用）。由此产生三个实测后果：

1. 冒烟进程（定时器驱动、无输入事件）里新开槽位**永不物化**：factory 已
   赋值但 `ensure_updated` 不被调用，页面不存在。`--todo-persistence-smoke`
   通过公共 API `window.dispatch_event(WindowEvent::PointerMoved)` 泵一次
   输入事件解决（等价于交互场景中用户移动鼠标必然触发的通道）。
2. 纯绑定属性（分段计数、错误文本）立即更新，动态树（行、空态提示）
   滞后到下一次 pass —— 交互使用中被每帧输入事件掩盖，自动化/无头场景
   是硬约束。
3. `--loop-smoke` 的最终存活探针依赖持续渲染（渲染帧驱动物化）。本次
   首轮在并发窗口活动（另一实例启动抢焦点）下失败（90.2s vs e5 的
   250-310s，渲染中途停止后探针命中已销毁实例）；单独复跑通过。结论：
   loop-smoke 必须独占运行，该环境敏感性记入冒烟运行规程。

**UIA 自动化面（补充 e6）**：LineEdit 支持 UIA ValuePattern.SetValue
（e6 记录的 TextEdit 不支持 SetValue 的限制仅适用于多行 TextEdit）；
ComboBox 无法通过 UIA 驱动（SetValue 只读、ExpandCollapse 不弹出 popup），
下拉改选只能真实点击 popup 项。行/分段标题是 TouchArea（无 UIA Invoke），
只能坐标点击；本 VDI 环境（无截屏能力 + UIA/Win32 坐标空间不一致）下
行级像素点击不可自动化。

## 功能面（以主仓为行为基准）

主仓事实源：`apps/desktop/src-tauri/src/tools/todo/`（types/reminders 常量
与完成语义）、`apps/desktop/src/utils/todoBuckets.ts`（分桶排序）、
`todoBuckets.test.ts`（用例口径）、`useTodoItem.ts`（提醒预设归一化）、
`docs/experience/todo.md`（时间字段语义、逾期只面向进行中、清空即存空）。

- 数据字典：`todo_items(id, title, status, priority, event_at, completed_at,
  reminder_presets, created_at, updated_at)`，`PRAGMA user_version = 1`
  版本迁移；提醒预设以逗号连接的预设字符串存储（固定 7 值枚举集，避免引入
  serde）。未知枚举值回退口径对齐主仓 normalizer（非法 status→pending、
  priority→P2）。
- 三段列表：进行中（P0>P1>P2>P3，同优先级内 event_at 升序、空值靠后、
  平手 id 降序）、最近一周已办（completed_at 日期 ≥ 今天-6 天）、更早已办；
  已办按 completed_at 降序、无 completedAt 落更早已办。用例口径对齐
  `todoBuckets.test.ts`（本地分钟精度文本下字典序即时间序）。
- 逾期：仅 pending/in_progress、按真实 event_at 判断（刷新时刻计算），
  行内红色事件时间 + "逾期"标记。
- 提醒预设：准点/5m/10m/30m/1h/1d/2d 对齐主仓 `REMINDER_PRESET_OFFSETS`
  （0/5/10/30/60/1440/2880 分钟），归一化（去重、按提前量升序、丢弃
  unknown/none）对齐 `useTodoItem.normalizeReminderPresets`。
- 完成语义：对齐主仓状态迁移 SQL——`completed_at = CASE WHEN 'completed'
  THEN COALESCE(completed_at, now) ELSE NULL END`（保持首次完成时间、
  回退清空）。

### 有意适配（与主仓偏离，均已记录）

1. 存储/展示统一 `YYYY-MM-DD HH:mm` 本地分钟精度文本，而非主仓 UTC ISO
   串：字典序即时间序、表单回显免格式转换、chrono NaiveDateTime 直接解析；
   主仓"禁止 UTC 偏移解析"经验平移为"本地时间构造 + 无时区串"。
2. 主仓排序中的置顶位（pinned）未移植：MVP 数据模型无该列（spec 数据
   字典未含），`todoBuckets.test.ts` 的 pinned 用例无对应物。
3. MVP 排序只用 eventAt；主仓 `itemSortTime` 同样只读 eventAt（displayAt
   不参与排序），语义一致，未移植 displayAt 列。
4. 提醒为应用内横幅（会话内去重）；系统级通知/独立窗口/通知中心留待后续。

## 集成摩擦（试点核心观测）

1. 动态树物化滞后（见上，平台发现 1-3）。
2. **rusqlite bundled 编译成本**：实测重构建 8.9s（见 Environment），远低于
   预期的"C 源码编译重拖累"——对主仓（已依赖 rusqlite bundled）迁移无新增
   成本，对原型也几乎无感。
3. **无日期选择器**：校验型文本输入成立（Q3），但需自行处理"日期段必须
   两位月日、时间段允许 H:MM"这类口径细节，主仓正则口径需逐条移植测试。
4. **时间语义移植成本**：低。chrono 的 NaiveDateTime/Local 与主仓本地时间
   构造规则直接对齐；`compute_remind_at`（事件时间 - 提前量）一行移植。
5. **Slint 语言细节**（本次新增踩坑）：global 函数用于属性绑定必须声明
   `pure`；`if` 分支作用域内的命名元素在分支外不可见（表单互斥改用
   `visible` 切换——布局忽略隐藏分支，配合定高容器保证切换时列表不跳动）；
   函数体内 `let` 局部变量赋给属性后被 move，需先取比较结果再赋值
   （codegen 限制）；`changed` 处理器只能挂在属性所属元素上。
6. **发现的并已修复缺陷（共两处，均由验证/评审发现）**：
   - 分段折叠的 `toggle-collapse()` 回调在页面侧未接线（三个分段全部
     失效）——由 T2 交互验证发现（点击分段头无任何效果），修复为页面级
     bool 属性取反。教训：回调链"声明了但没接"编译期不报错，交互矩阵
     必须覆盖每个声明回调。
   - 编辑表单不回显提醒预设 → 每次编辑保存把预设静默清空——由 code-review
     的 Spec 轴发现。修复：`TodoItemData` 增加 7 个预设 bool 位，open-editor
     逐位回显，保存走同一组复选框；测试改为钉住"编辑后预设保留"。
     教训：列表行承载的是展示形态（摘要文本）时，编辑表单还需要机器可读
     形态，二者缺一就会产生数据丢失。
7. **评审后重构（提醒去重 key 设计）**：原实现的保存路径需要反向清理
   会话去重表才能对齐主仓"修改事件时间或提醒预设时清理旧的已通知状态"，
   评审指出该清理与扫描共享状态耦合。重构为把 event_at 并入去重 key
   `(item_id, preset, event_at)`：修改事件时间/预设 → 新 key 自动重新
   可触发，标题修改不重触发，保存路径零耦合。

## 成本对比（B 试点 vs C 试点）

| 项 | B（Base64，e6） | C（Todo，本次） |
| --- | --- | --- |
| .slint | ~120 行 | +478 行（enum/struct/global/分段组件/双表单/三段列表） |
| Rust 纯函数+存储 | ~230 行（含测试） | ~1190 行（todo_model 761 + todo_store 426，含 28 个测试） |
| Rust 接线 | ~45 行 | ~440 行（CRUD/扫描/冒烟桥 setup） |
| 冒烟 | 0 新增 | +1（两阶段自 spawn，~100 行） |
| 依赖 | 2（base64、arboard） | +2（rusqlite bundled、chrono） |
| 共享接口 | 宏 setup 钩子（第 4 参） | 宏冒烟钩子工厂（第 5 参）+ ToolView 2 个冒烟桥字段 + MainWindow 2 个冒烟回调 |

复杂度跨越（无状态单字符串协议 → 持久化多字段 CRUD + 定时 + 分段列表）
的增量约为 B 试点的 3-4 倍，但增量仍全部落在"页面自身 + setup 钩子 + 存储
模块"内，未出现中央注册表、组件外快照或每页多连接信号。行数对基线：
main.slint 429→907、workspace.rs 564→1228、main.rs 236→410。

## 验证证据

- `cargo test`：57 passed（20 个 todo_model 测试对齐主仓分桶/排序/提醒
  调度/日期解析口径；8 个 todo_store 测试（迁移/独立连接往返/完成语义/
  枚举回退，先红后绿）；25 个既有 base64/workspace 测试未动；新增协议
  钉子、目录替换、进程内交互流程共 4 个测试）。
- 六条冒烟零退出（最终构建）：`--startup-smoke`、`--focus-smoke`、
  `--state-smoke`、`--cycle-smoke`、`--todo-persistence-smoke`、
  `--loop-smoke`（100 次循环两轮复跑：252.2s 与 474.0s，均零退出、无崩溃
  签名；运行时长方差大，与 e5 记录的 250-470s 区间一致；此前一轮 90.2s
  失败系并发窗口活动干扰渲染，见平台发现 3）。
- `--todo-persistence-smoke`（新增，fail-closed）：阶段一 GUI 进程经活动
  页面真实 create-item 回调写入标记数据后退出；阶段二新进程打开 Todo 标签
  断言标记在页面模型中，关标签重开（新组件实例）再断言。标记标题含中文
  与空格（"冒烟标记 smoke-marker-42"），DB 与交互库隔离
  （`SLINT_TODO_DB=data/todo-smoke.db`，每次重置）。
- 交互实例实际操作验证（UIA over UIA，真实 GUI 进程）：侧栏按钮打开页面、
  创建事项（含提醒多选）、空标题错误反馈（"标题不能为空"）、坏日期错误
  反馈（"时间格式不正确，应为 YYYY-MM-DD HH:mm"）、关标签重开后行数据在
  ——均通过 UIA 树读回确认。
- 进程内 GUI 测试（`todo_page_interaction_flow`）：真实 TodoTool 实例 +
  todo_setup 真实回调，覆盖创建/失败反馈不落库/优先级先于时间排序/编辑改
  名与清空事件时间/编辑后提醒预设保留/逾期标记（含 in_progress 仍逾期、
  已办不逾期）/状态流转 pending→in_progress/完成入最近一周已办/删除/提醒
  横幅触发与会话内去重/改标题不重触发/改事件时间后重新触发。
- code-review（双轴，定点 HEAD 工作区差异）结论已消化：修复上述编辑回显
  缺陷；去重 key 重构；列表刷新失败从仅 stderr 降级改为页面可见
  load-error（写库成功语义不变，陈旧列表留可见诊断）。未采纳的评审建议
  如实记录：7 个提醒 bool 参数的数据团（Data Clumps）可通过 .slint 结构体
  收敛，留作后续重构（当前显式展开有利于试点阶段逐位核对协议）；逾期
  标记仅在 CRUD 刷新时刻重算（扫描不重建模型），规模上限试点一并处理。
- 修复记录：分段折叠回调未接线（见摩擦 6）。

### 边界与未验证项（如实记录）

- **未做视觉验收**：VDI 会话无截屏能力（CUA helper 不支持 Windows Graphics
  Capture），浅色主题、空态、错误态、逾期标红、分段折叠的视觉效果仅经
  a11y/UIA 结构确认（元素存在、文本正确、层级正确），未经人眼/截图确认，
  不宣称视觉验收完成。
- 优先级/状态下拉改选未交互验证：ComboBox 无法经 UIA 驱动（见平台发现），
  改选路径由协议映射测试（索引→枚举）与分桶排序测试覆盖；行内"完成"按钮
  的 completed 流转已验证。
- 状态流转 in_progress→completed 经 `complete-item`（行内按钮）验证；
  completed→pending 的回退仅存储层测试覆盖。
- 循环压测（loop-smoke）必须独占运行（见平台发现 3）。
- 未移植（范围外，非遗漏）：周期系列/动作绑定/PM 关联/分类/快速添加解析/
  相对日期/日历视图、系统级通知、批量操作/拖拽/搜索、虚拟化列表（规模
  数十到数百行沿用非虚拟化）、pinned 置顶位（MVP 模型无此列）。

## Decision

C 试点通过：持久化（SQLite）、定时（Timer 周期扫描）、复杂表单（多字段
校验 + 分段列表）三类能力均可在"常驻容器槽位 + 小接口 + setup 钩子"路线
上承载，未出现破坏槽位池/可见性切换/销毁路径的需求；写入路径确认不需要
组件外状态快照（状态源是 DB 文件）。新增接口面为测试专用冒烟桥（宏第 5 参
+ ToolView 字段 + MainWindow 回调，合成页默认 no-op），与 e6 的 setup 钩子
同量级。该结论可作为原生 Slint 方向产品决策的输入；是否并入 wayfinder
由用户决定。
