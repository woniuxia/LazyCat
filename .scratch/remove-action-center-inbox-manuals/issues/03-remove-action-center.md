# 03 移除动作中心及下游绑定

**What to build:** 彻底移除「动作中心」整层：面板、组合编辑、运行历史、定义/目标、dispatch 引擎、Spotlight provider、运行通知，以及它在任务清单（`actionBinding` 绑定与提醒摘要）和上线包（dispatch intent / 派发取消）中的全部下游接线。上线包回退为只能从自身面板手动启动；任务清单不再支持「绑定动作」。数据表与历史行保留不动。完整背景见 `../spec.md`。

**Blocked by:** 02

**Status:** resolved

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

- [x] `grep -rn "action-center\|actionCenter\|action_center\|actionCombination\|actionBinding\|actionType\|actionDispatch" apps/desktop/src apps/desktop/src-tauri/src` 零命中（`release_package.rs` 旧库迁移及其测试除外，见下）
- [x] `grep -rn "tool:action-center" apps/desktop/src` 零命中；`contract_tests` 全绿
- [x] `git diff` 中 `release_package.rs` 的旧库迁移分支无改动，无任何新增 `DROP TABLE`
- [x] 上线包仍能手动启动打包（面板主路径不受影响）；任务清单创建/编辑/提醒/周期任务等其余能力不变
- [x] 全局通知仍能展示任务提醒与关注事项提醒，仅失去动作组合通知
- [ ] `cargo test`（在 `apps/desktop/src-tauri`）全绿 — **未达成**：904 passed / 4 failed，仍为已知的 `release_package_log` 临时目录用例（与 01 基线一致）
- [x] `pnpm test`、`pnpm typecheck`、`pnpm --filter @lazycat/desktop build:web` 全绿（121 文件 / 1328 用例全通过）
- [x] `git diff --check` 干净

## Comments

### 2026-11-28 实施完成（resolved，带 1 项未达成项）

**实际比工单多出的范围（均为删域后的死代码，不删会新增 20 条 dead_code 警告）**：动作中心作为原子动作的宿主，还养着一批只为它存在的“动作目标”适配函数：

- `hosts.rs`：`list_action_targets_with_conn`、`activate_action_target`
- `browser_profiles.rs`：`decode_action_target`、`build_action_targets`、`list_action_targets_with_conn`、`launch_action_target(_with)` 及 2 个动作目标测试
- `launcher.rs`：`LauncherActionEntry`、`load_action_entry_with_conn`、`action_entry_availability`、`list/load/launch_action_target*` 整簇
- `request_forward`：`encode/decode_action_error`、三个 action target 函数、`encode_action_target_error`；`model.rs` 的 `RequestForwardActionError`、`DecodedRequestForwardErrorEnvelope`、`decode_request_forward_error`、`RequestForwardErrorCode::as_str`
- `usage.rs`：`RESOURCE_ACTION_COMBINATION` 与 `ACTION_RUN` 常量（含白名单条目与对应测试行）

**保留的动作目标测试**：`request_forward_running_is_already_satisfied_without_auto_start_mutation` 改用 `manager.start_loaded_if_needed` 直接验证（保留自动启动与失败重试的覆盖），未删除；只删了完全依赖已移除错误封装的 `request_forward_action_target_failure_uses_structured_error_contract`。

**测试文件处理**：删除动作中心专属用例共 13 个（`GlobalNotificationPopup` 3、`ReleasePackagePanel` 6、`toolCatalog` 1、`useTodoItem` 1 个文件、`useNavigationHandoff` 与 `navigation-handoff` 改为仅验证热点导航），并同步修正 `ReleasePackagePanel.test.ts` 中以 `applyActionDispatchIntent` 为 slice 边界的写法（改为 `retryUploadTargets`）；运行期间 `pnpm test` 从 10 个失败收敛到 **121 文件 / 1328 用例全绿**。

**验证（均实际运行）**：`pnpm typecheck` 两包通过；`build:web` 成功并再生 `components.d.ts`（`ActionCenterPanel`/`ActionCombination*`/`ActionRunHistory` 条目全部消失）；`pnpm test` 全绿；`cargo test` 904 passed / 4 failed（仅剩已用 stash 在 HEAD 复现过的 `release_package_log` 临时目录问题，1014→904 的差额是被移除域自带的用例）；`cargo check --tests` 仅剩 `release_package_log_follow.rs` 的 2 条既有警告；`git diff --check` 干净。

### 2026-11-28 收尾补记（33283a1 之后）

当时标为「未达成」的 `cargo test` 4 个失败已由 `33283a1` 修复（根因是 `MAX_AGE_DAYS = 90` 清理逻辑撞上写死的 2026-08 夹具，不是「临时目录类」），HEAD 全量为 **908 passed / 0 failed / 3 ignored**。其余验证维持全绿：`pnpm test` 121/1328、`pnpm test:e2e` 8/8、`pnpm typecheck`、`build:web`、`git diff --check`。
