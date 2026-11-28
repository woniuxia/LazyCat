# Spec：移除动作中心、收纳箱与离线手册

- 日期：2026-11-28
- 状态：已确认（grill-with-docs 会话，8 项决策逐题用户确认）
- 先例：番茄钟与挂件移除（ADR 0008 + `.scratch/pomodoro-widget-removal/`，代码单提交、数据保留不 drop）；API/DB 工作台移除（不 DROP TABLE、不删遗留 KV、不加清理代码）

## 目标

彻底移除三个工具域的用户能力与全部代码，使：

- 侧边栏/工具目录/Spotlight 不再出现「动作中心」「收纳箱」与「离线手册」三个分组项；
- Rust 与前端无死代码、无孤儿模块、无指向已删通道；
- 三个域之外的既有功能行为不变（Vault、请求转发、上线包手动打包、剪贴板智能建议、任务清单的其余能力）；
- 交付体积减少 `resources/manuals` 的 148MB / 1714 个跟踪文件；
- 遗留用户数据按既有惯例保留。

## 已确认决策

| # | 问题 | 结论 |
| --- | --- | --- |
| Q1 | 动作中心移除深度：它的原子动作包裹了上线包/请求转发/Hosts/浏览器身份/启动器，`dispatch` 被上线包面板与任务清单消费 | **整层删除**。面板、组合编辑、运行历史、定义/目标、dispatch 引擎、Spotlight provider、运行通知全删；任务清单的「绑定动作」（含 Rust `actionBinding` 字段与提醒摘要）一并移除；上线包只能从自己面板手动启动。理由：`all_definitions()` 只返回 `release_package.run` 一个可绑定动作，保留调度层等于为一个动作养 7.4k 行 |
| Q2 | 离线手册：代码仅 ~350 行，资源 148MB / 1714 个跟踪文件 | **全删**：面板 + `manual-` 前缀分支 + 两个 Rust 模块 + `resources/manuals` 整目录 + 打包配置与脚本闸门 + 侧边栏分组 |
| Q3 | 遗留数据（`action_*` 5 张表、`inbox_*` 4 张表 + FTS、`inbox-assets` 磁盘目录、`inbox_*`/`menu_visibility`/`tool_search_meta_v1` 等 KV） | **保留不删**：不 `DROP TABLE`、不删 KV、不加清理与迁移代码。不删表的额外理由：`release_package.rs` 的旧库迁移分支直接 `UPDATE action_bindings/action_dispatches` 且其测试构造这两张表，删表要连带改迁移与测试，收益为负 |
| Q4 | 交付切分 | **四阶段串行**：① 离线手册 → 验证+提交 → ② 收纳箱 → 验证+提交 → ③ 动作中心 → 验证+提交 → ④ 文档与 ADR → 提交。动作中心放最后（耦合最深、风险最高） |
| Q5 | 收纳箱移除后剪贴板能力去留 | **只删采集与面板**：后台线程保留，仅保留 `EVENT_CLIPBOARD_CHANGED` 序号广播；剪贴板智能建议条原样可用（内容读取仍在前端、受 `clipboard_detection` 设置控制，隐私面不变）；`suppress_clipboard_capture` / `suppress_clipboard_image` 及其全部调用点随采集删除（没有采集就没有可抑制对象） |
| Q6 | 历史设计/计划文档 | **删 5 份功能专属文档**；`docs/superpowers/plans/2026-07-30-dependency-governance-plan.md` 等零散提及按历史事实保留原样 |
| Q7 | 手册抓取链路 | **一并删除**：`scripts/scrape-mdn-js.mjs`、`manuals:sync:mdn-js`、devDependency `puppeteer-core`（全仓只有该脚本使用）、`resources/manuals/README.md` |
| Q8 | 经验文档与 ADR | **新建 ADR 0014**；`docs/experience/vault-and-inbox.md` 改名 `vault.md` 并摘除 Inbox 两节，同步三处索引；`manuals-and-resources.md` 只摘「离线手册接入」一节；改写 `architecture.md` 中已失效的「不能按 capture 关键词批量清理」警告 |

### 保持行为不变的两处平移（按 Q5/Q8 推得，非新决策）

- `tool:inbox:open-path`（在资源管理器打开/定位路径）是剪贴板建议条「打开路径」动作的唯一实现，删 `inbox` 域会破坏它。按 ADR 0008 把 `guards.rs` 平移为 `tools/system_idle.rs` 的同一处理法，将 `open_path` 平移到中立位置（`tools/system.rs`，通道名随之改为 `tool:system:open-path`），建议条改调新通道，用户可见行为不变。
- `release_package::list_action_target_rows` 仅被 `action_center/definitions.rs` 使用，随动作中心一起删除。

## 关键事实（2026-11-28 探查结论）

- **动作中心是跨工具调度层，不是独立工具**：`action_center/atomic_actions.rs` 的原子动作含 `release_package.run`、`hosts.activate`、`browser_profile.launch`、`request_forward.start`、`launcher.launch`；`definitions.rs` 的 `all_definitions()` 只返回 `release_package.run`，即任务清单可绑定的动作只有一个。
- **双向耦合点**：Rust 侧 `todo/items.rs`（`apply_todo_binding_patch` 等 4 个函数）、`todo/reminders.rs`（`todo_reminder_action_summary`）、`todo/mod.rs`（多处测试直接 `INSERT INTO action_bindings`）、`release_package_runtime.rs`（`finish_release_package_run`、`associate_release_package_run`）、`global_notification.rs`（`CombinationRunDetail`、`build_action_combination_notification`、`global_notification_open_action_run`）；前端侧 `types/todo.ts`（import `action-center` 类型）、`useTodoActionBinding`、`TodoPanel/TodoDetailEdit/TodoDetailView`、`ReleasePackagePanel`（`watchPendingIntent` + `dispatch-cancel`）、`GlobalNotificationPopup`、`useNavigationHandoff`、`utils/navigation-handoff`、`spotlight/types` 的 provider 联合类型。
- **收纳箱是唯一「应用级后台常驻 + 隐私同意」的功能**：`background.rs` 的剪贴板监控每 700ms 轮询序号并调 `inbox::process_clipboard_change`，同时 emit `EVENT_CLIPBOARD_CHANGED`；`App.vue` 在 `onMounted` 强制征求采集同意；`SettingsPanel` 有独立设置节与 5 个 `inbox_*` 键。
- **剪贴板抑制是横切硬依赖**：`background.rs`（Tauri command）、`image.rs`（写入剪贴板后抑制）、`ReferenceCard.vue`、`utils/vaultClipboard.ts`、`VaultPanel.vue` 共 5 处调用，删 `inbox` 域必然编译失败。
- **离线手册零代码耦合**：全仓仅 5 处引用（toolCatalog 分组、tool-registry 前缀分支、App.vue props 注入、ManualPanel、bridge 通道），Rust 侧仅 `main.rs` 启动与 `tools/mod.rs` 注册。**但有打包硬闸门**：`scripts/release-all-win.ps1` 的 `$required` 含 `"manuals"`，缺目录直接 `throw`；`tauri.conf.json` 与 `tauri.conf.webview2.json` 各一条资源映射。
- **数据库没有中央迁移目录/版本表**：各域自带 `ensure_schema`，由 `tools/helpers.rs` 统一调用（动作中心 `:139`，收纳箱 schema 在同文件内）。
- **契约测试是强制同步点**：`tools/contract_tests.rs` 解析 `bridge/tauri.ts` 的 `CHANNEL_MAP` 并与各域 `supported_actions()` 对账，三个域分别登记在 `DOMAINS` 中，删通道必须同步删域。
- **已删 id 无崩溃风险**：`favorites`、`menu_visibility`、`tool_search_meta_v1`、`usage_daily` 中的残留 ID 分别由 `isRealToolId` 过滤或仅作统计，保留即可。
- **`components.d.ts` 是构建期自动生成文件**，删除源文件后重新构建，不手改。

## 工单

1. [01 移除离线手册功能与全部耦合](issues/01-remove-manuals.md)
2. [02 移除收纳箱功能与采集链路](issues/02-remove-inbox.md)（Blocked by 01）
3. [03 移除动作中心及下游绑定](issues/03-remove-action-center.md)（Blocked by 02）
4. [04 文档收尾与 ADR](issues/04-docs-closeout.md)（Blocked by 01、02、03）

## 非目标

- 不 `DROP TABLE`、不删除 `inbox-assets` 目录、不清理任何遗留 KV 与 `usage_daily` 行；
- 不修改 `release_package.rs` 的旧库迁移分支（有 `table_exists` 守卫，缺表自动跳过）；
- 不改写历史 plan/spec 中的零散提及，不重写 git 历史或缩减 packfile；
- 不删除剪贴板智能建议条，不改变 `clipboard_detection` 行为；
- 不动 `.worktrees/` 下的历史工作树、`dist/` 与 `dist-renderer/` 产物；
- 不新增 GLOSSARY 条目：三个概念整体退出领域词汇，无残留歧义；
- 不做 UI 启动视觉冒烟（沿用先例，非视觉验收；需要时另行申请）。
