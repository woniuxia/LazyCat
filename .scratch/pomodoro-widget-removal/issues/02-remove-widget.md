# 02 移除桌面挂件功能及全部耦合

**What to build:** 彻底移除桌面挂件（Widget）：Rust `tools/widget/` 目录（guards.rs 除外——平移为 `tools/system_idle.rs`）、前端 Widget 组件族、注册/IPC/事件、todo→挂件刷新 hook、navigation-handoff 的 widget 分支、capabilities 窗口标签。Vault 系统空闲锁必须不受影响。只做移除与必要引用清理，不改文档。完整背景见 `../spec.md`。

**Blocked by:** 01 — 移除番茄钟功能及全部耦合

**Status:** ready-for-agent

## 改动范围（探查基线，行号为 2026-09-05 快照，以实际代码为准）

Rust 平移（Q1 决策）：
- `apps/desktop/src-tauri/src/tools/widget/guards.rs` → `apps/desktop/src-tauri/src/tools/system_idle.rs`（内容基本原样，模块注释与可见性按新位置微调）
- `apps/desktop/src-tauri/src/tools/mod.rs`：新增 `pub mod system_idle;`
- `apps/desktop/src-tauri/src/tools/vault.rs`（约 18、1649）、`vault_lock.rs`（约 3）：`use super::widget::guards::…` 改为 `use super::system_idle::…`
- guards 的非 Windows 兼容分支与 `seconds_idle()` 兼容接口保留

Rust 删除：
- `apps/desktop/src-tauri/src/tools/widget/` 其余 10 文件：mod.rs、widget.rs、session.rs、pulse.rs、apply.rs、config.rs、data.rs、dashboard_logic.rs、conflicts.rs、diagnostics.rs

Rust 编辑：
- `apps/desktop/src-tauri/src/tools/mod.rs`：删 `pub mod widget`（约 57）、todo 成功后通知挂件的 hook（约 63–66 与 `todo_data_changed`/`TODO_WIDGET_REFRESH_ACTIONS`/`domain_static`，约 176–190；确认无其他消费者后整体删除）、dispatch `"widget"`（约 116）、supported_actions 条目（约 168）、`execute_tool_with_app` 的 widget 分支（约 206）
- `apps/desktop/src-tauri/src/tools/contract_tests.rs`：ALL_DOMAINS 删 `"widget"`（约 54）、删测试 `widget_refresh_whitelists_are_supported_actions`（约 168）
- `apps/desktop/src-tauri/src/main.rs`：删 `tools::widget::pulse::start(...)`（约 351）与 `tools::widget::on_app_exit(...)`（约 406）
- `apps/desktop/src-tauri/src/events.rs`：删 WIDGET_COLOR_MODE/WIDGET_DASHBOARD_DATA/WIDGET_NAVIGATE 三个常量及 ALL 数组条目（约 10–12、35–37）

前端删除：
- `apps/desktop/src/components/WidgetPanel.vue`、`WidgetCanvas.vue`、`WidgetTodoList.vue`、`WidgetExtensionSlot.vue`
- `apps/desktop/src/WidgetCanvasApp.ts`
- `apps/desktop/src/types/widget.ts`

前端编辑：
- `apps/desktop/src/tool-registry.ts`（约 62：删 widget 注册）
- `apps/desktop/src/composables/toolCatalog.ts`（约 32：删目录项「桌面挂件」）
- `apps/desktop/src/bridge/tauri.ts`（约 517–528：删 12 条 `tool:widget:*` 通道映射）
- `apps/desktop/src/bridge/events.ts`（约 23–28：删 3 个 WIDGET_* 常量）
- `apps/desktop/src/main.ts`（约 23–24：删 `view=widget-canvas` 分支）
- `apps/desktop/src/composables/useNavigationHandoff.ts`：删 WIDGET_NAVIGATE 监听与 `onWidgetNavigate`，**文件保留**（action-center 等仍用）
- `apps/desktop/src/utils/navigation-handoff.ts` + `navigation-handoff.test.ts`：删 `normalizeWidgetNavigation`/WidgetNavigatePayload 相关用例，其余导出与用例保留
- `apps/desktop/src/types/navigation-handoff.ts`（约 26–31：删 WidgetNavigatePayload/WidgetNavigationIntent，文件保留）
- `apps/desktop/src/App.vue`（约 464–470：删 `onWidgetNavigate` 回调块）

配置：
- `apps/desktop/src-tauri/capabilities/default.json`（约 12：删 `"widget"` 窗口标签）

## 验收清单

- [ ] `tools/widget/` 目录不复存在；`tools/system_idle.rs` 存在且仅被 vault.rs/vault_lock.rs（及可能的 mod.rs）引用
- [ ] Vault 系统空闲锁相关测试全部通过（vault.rs 内 `test_system_idle_expiry_clears_session_key` 等）
- [ ] `grep -ri "widget" apps/desktop/src apps/desktop/src-tauri/src` 零命中（注释/历史文档不在范围内）
- [ ] `user_settings` 表中 `widget.*` 键值保留，无删除数据的代码
- [ ] todo 工具执行成功后的刷新 hook 摘除后，todo 功能测试全绿
- [ ] `cargo test`、`pnpm test`、`pnpm typecheck`、`build:web` 全绿；`git diff --check` 干净

## Comments
