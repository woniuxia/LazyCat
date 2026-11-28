# 03 移除动作中心及下游绑定

**What to build:** 彻底移除「动作中心」整层：面板、组合编辑、运行历史、定义/目标、dispatch 引擎、Spotlight provider、运行通知，以及它在任务清单（`actionBinding` 绑定与提醒摘要）和上线包（dispatch intent / 派发取消）中的全部下游接线。上线包回退为只能从自身面板手动启动；任务清单不再支持「绑定动作」。数据表与历史行保留不动。完整背景见 `../spec.md`。

**Blocked by:** 02

**Status:** open

## 改动范围（探查基线，2026-11-28 快照，以实际代码为准）

前端删除：
- `components/ActionCenterPanel.vue` 与 `ActionCenterPanel.test.ts`
- `components/action-center/`（`ActionCombinationEditor.vue` / `ActionCombinationList.vue` / `ActionRunHistory.vue`）
- `composables/useActionCombinations.ts`(+test)、`useActionCenterNavigation.ts`(+test)、`useActionDispatchIntent.ts`(+test)、`useTodoActionBinding.ts`(+test)
- `utils/actionCombination.ts`(+test)
- `spotlight/providers/action-center.ts`(+test)
- `types/action-center.ts`
- 任务清单绑定相关测试文件（如 `components/todo/TodoActionBinding.test.ts`）

前端编辑：
- `composables/toolCatalog.ts`：删 `action-center` 项（+ 其测试中相关断言）
- `tool-registry.ts`：删注册
- `types/index.ts`：删 action-center 类型 re-export
- `bridge/tauri.ts`：删 `tool:action-center:*` 全部通道（定义/目标/绑定/dispatch/取消/最新 dispatch/组合 CRUD）
- `bridge/events.ts`：删动作中心事件常量
- `types/todo.ts`：删对 `action-center` 类型的 import 与 `actionBinding` 字段
- `components/todo/TodoPanel.vue`、`TodoDetailEdit.vue`、`TodoDetailView.vue`：删「动作 / 打包配置」表单项、动作摘要、`actionType` 状态与事件
- `components/ReleasePackagePanel.vue`(+test)：删 `watchPendingIntent` / `applyActionDispatchIntent` / `stopPendingActionDispatch` / `pendingActionDispatchId` 及运行参数里的 `actionDispatchId`
- `components/GlobalNotificationPopup.vue`(+test)、`utils/globalNotification.ts`(+test)、`types/global-notification.ts`：删动作组合通知与点击跳转
- `composables/useNavigationHandoff.ts`、`utils/navigation-handoff.ts`(+test)、`types/navigation-handoff.ts`：删 `ACTION_CENTER_DISPATCH_REQUEST` 与 `action-center` 导航目标
- `App.vue`：删 dispatch 事件监听与 `action-center` 定向导航分支
- `spotlight/types.ts`：provider id 联合类型删 `"action-center"`；`SpotlightPanel.vue`、`components/settings/SpotlightSettings.vue`：删对应 provider import

Rust 删除：
- `apps/desktop/src-tauri/src/tools/action_center/` 整目录（`mod.rs` / `atomic_actions.rs` / `bindings.rs` / `combination_executor.rs` / `combination_runs.rs` / `combinations.rs` / `definitions.rs` / `dispatches.rs`，约 7416 行）

Rust 编辑：
- `tools/mod.rs`：删 `pub mod action_center`、dispatch 分支、`supported_actions()` 条目
- `tools/contract_tests.rs`：`DOMAINS` 删 `"action_center"` 及其 channel 断言
- `events.rs`：删动作中心事件常量与 `ALL` 数组条目
- `main.rs`：删启动时的未完成 dispatch 恢复
- `tools/helpers.rs`：删 `action_center::ensure_schema` 调用（表与数据保留，只是不再新建）
- `tools/todo/items.rs`：删 4 个绑定函数的 import 与调用；`todo/mod.rs`：删绑定相关测试；`todo/reminders.rs`：删 `todo_reminder_action_summary`；`todo/types.rs`：删 `ReminderActionSummary`
- `global_notification.rs`：删 `CombinationRunDetail` 依赖、`build_action_combination_notification`、`global_notification_open_action_run`、提醒里的 `action` 字段与相关测试
- `tools/release_package_runtime.rs`：删 `finish_release_package_run` 与 `associate_release_package_run` 调用及 `action_dispatch_id` 参数链
- `tools/release_package.rs`：删仅为动作中心服务的 `list_action_target_rows`

不改（重要）：
- `action_bindings` / `action_dispatches` / `action_combinations` / `action_combination_steps` / `action_combination_runs` / `action_combination_run_steps` 表结构与全部历史行
- `release_package.rs` 中带 `table_exists` 守卫的旧库迁移分支与其测试
- `usage_daily` 里 `action-combination` 行、Spotlight 配置里已失效的 `action-center` provider 项（读配置时被白名单过滤）

## 验收清单

- [ ] `grep -rn "action-center\|actionCenter\|action_center\|actionCombination\|actionBinding\|actionType\|actionDispatch" apps/desktop/src apps/desktop/src-tauri/src` 零命中（`dist*`、`useTodoCrudActions` 之类无关命名需人工确认）
- [ ] `grep -rn "tool:action-center" apps/desktop/src` 零命中；`contract_tests` 全绿
- [ ] `git diff` 中 `release_package.rs` 的旧库迁移分支无改动，无任何 `DROP TABLE`
- [ ] 上线包仍能手动启动打包（面板主路径不受影响）；任务清单创建/编辑/提醒/周期任务等其余能力不变
- [ ] 全局通知仍能展示任务提醒与关注事项提醒，仅失去动作组合通知
- [ ] `cargo test`（在 `apps/desktop/src-tauri`）全绿
- [ ] `pnpm test`、`pnpm typecheck`、`pnpm --filter @lazycat/desktop build:web` 全绿
- [ ] `git diff --check` 干净

## Comments
