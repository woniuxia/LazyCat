# Slint 调试原型（动态标签页 demo）

2026-08-29 从归档
[`docs/archive/native-rust-gui/slint-2026-08-28`](../../docs/archive/native-rust-gui/slint-2026-08-28/README.md)
恢复到 `demos/`，作为功能试验的起点。它是独立 cargo 项目，不读写 LazyCat 用户数据，
也不接入 Tauri 应用。

## 已知风险（恢复自当时的硬门槛失败记录）

Slint 1.17.1 的动态标签页在前两条实现路线上都命中过崩溃，扩展功能前先读
[`evidence/e3-stage-1-dynamic-tabs.md`](evidence/e3-stage-1-dynamic-tabs.md)
和 [`evidence/e4-persistent-page-containers.md`](evidence/e4-persistent-page-containers.md)：

- 复用预创建的组件句柄：保留状态，但切换标签页时出现陈旧焦点 ID 和
  `properties.rs: Recursion detected` 递归属性 panic（20 次崩 9 次）；
- 在 `ComponentFactory` 内重建句柄：焦点稳定，但离开快照拿不到活动组件状态，
  反复重建触发 FemtoVG `Unable to create Texture object` panic；
- `ComponentContainer` 内使用 `ListView` 会独立触发启动期递归布局，
  当时用非虚拟化 `ScrollView` 规避（该限制仍未解除）。

当前代码走的是第三条路线：每个标签页一个常驻 `ComponentContainer` 槽位，
切换只改可见性，组件树不重建、不搬家（见 e4）。五条冒烟都必须以零退出通过，
剩余风险边界见 [`evidence/e5-cycling-and-environment.md`](evidence/e5-cycling-and-environment.md)。

## B 阶段试点：真实工具接入（2026-08-29）

目录第 7 项 "Base64 tool" 已从合成页（`Base64Tool inherits TextTool`）替换为
真实实现：输入 → 实时编解码 → 复制输出，解码方向按主仓 `base64.ts` 的判型
逻辑自动选择 Standard/URL-safe 并对非法输入报错。行为基准与集成摩擦记录见
[`evidence/e6-real-tool-pilot.md`](evidence/e6-real-tool-pilot.md)。

试点新增两个依赖（Slint 保持 `=1.17.1` 不变）：`base64 0.22`（对齐主仓
Tauri 后端的编解码引擎口径）与 `arboard`（系统剪贴板，文本模式）。
`tool_builder!` 宏因此增加了第 4 个可选参数：页面创建后的逐实例 setup 钩子，
用于附加 `compute`/`copy-output` 回调——Slint 的 global 按组件实例隔离，
MainWindow 级别实现不了容器内页面的回调。

## C 阶段试点：真实 Todo 工具（持久化与恢复）（2026-08-30）

目录第 6 项 "Todo 清单" 已从合成页（`TaskListTool inherits ListTool`）替换为
真实实现：三段列表（进行中/最近一周已办/更早已办，分段折叠）、新建/编辑/
完成/删除（删除两步确认）、`YYYY-MM-DD HH:mm` 校验型事件时间输入、多选提醒
预设（准点/5m/10m/30m/1h/1d/2d）+ 页内 `slint::Timer` 周期扫描的应用内横幅
提醒（会话内去重）。行为基准与 Q1-Q3 结论见
[`evidence/e7-todo-persistence-pilot.md`](evidence/e7-todo-persistence-pilot.md)。

试点新增 `rusqlite 0.32`（bundled，版本对齐主仓）与 `chrono 0.4`；数据写入
原型私有 SQLite（`data/todo.db`，gitignore，`SLINT_TODO_DB` 可覆盖）。状态源
是 DB 而非组件实例：关标签销毁组件、重开从 DB 重载，槽位池/快照机制未触碰。
已知平台约束：Slint 1.17.1 的动态树物化由输入事件/渲染帧驱动——交互使用
无感，但自动化/冒烟需要显式派发输入事件（详见 e7）。

## D 阶段：Todo UI 优化与月历时间选择器（2026-08-30）

TodoTool 整页 UI 重设计（TodoTheme 设计令牌、卡片式表单、胶囊徽标、悬停
过渡的三段列表），并新增自绘月历时间选择面板（月导航/日格/时分 SpinBox/
快捷预设/实时预览，日历数学为纯 Slint 的 Hinnant 算法），事件时间不再
只能手敲文本。关键平台发现：**`if` 条件子树销毁-重建后二次物化会打乱
`for` 循环索引绑定**（月历第二次打开即错乱），含 `for` 的动态子树必须
常驻实例 + `visible` 切换复用，打开时经 `opened()` 回调重同步状态。
详见 [`evidence/e8-todo-ui-optimization.md`](evidence/e8-todo-ui-optimization.md)。

## Run

```powershell
cd demos/slint-native-risk-prototype
cargo run
```

不需要 LazyCat 进程或数据库（Todo 数据写入原型私有 `data/todo.db`）。

自动冒烟（会短暂显示窗口后自动退出，全部预期零退出）：

```powershell
cargo run -- --startup-smoke            # 启动 + 连续打开 12 个标签页
cargo run -- --focus-smoke              # 开页/聚焦探针交替序列
cargo run -- --state-smoke              # 打开->设探针->切走->切回，验证状态保留
cargo run -- --cycle-smoke              # 设探针->关闭->重开，验证关闭即销毁状态
cargo run -- --todo-persistence-smoke   # 两阶段自spawn：GUI写入->进程重启->关标签重开，验证数据无损恢复
cargo run -- --loop-smoke               # 100 次最重页面关闭/重开循环压测（debug 构建约 4-5 分钟，须独占运行；偶发 FemtoVG 纹理 panic 或存活探针失败时原样重跑再判，见 e8）
```
