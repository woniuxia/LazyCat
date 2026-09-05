# 02 移除桌面挂件功能及全部耦合

**What to build:** 彻底移除桌面挂件（Widget）：Rust `tools/widget/` 目录（guards.rs 除外——平移为 `tools/system_idle.rs`）、前端 Widget 组件族、注册/IPC/事件、todo→挂件刷新 hook、navigation-handoff 的 widget 分支、capabilities 窗口标签。Vault 系统空闲锁必须不受影响。只做移除与必要引用清理，不改文档。完整背景见 `../spec.md`。

**Blocked by:** 01 — 移除番茄钟功能及全部耦合

**Status:** resolved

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

### 2026-09-05 实施完成（agent）

状态：全部改动范围完成，五条验证全绿。

验证证据（实际运行输出摘要）：

- `cargo test`（apps/desktop/src-tauri）：`987 running; 984 passed; 0 failed; 3 ignored`，全绿。定向复跑 vault 空闲锁：`test_system_idle_expiry_clears_session_key` ok，vault_lock 组 `6 passed; 0 failed`。注：`cargo test vault` 并行运行时 `resolved_server_credential_requires_session_and_keeps_password_out_of_metadata` 出现过一次因全局会话状态导致的偶发失败（单独运行及完整套件中均通过），为既有测试隔离波动，与 guards 平移无关。
- `pnpm test`：`Test Files 123 passed (123)，Tests 1316 passed (1316)`，全绿。
- `pnpm typecheck`：packages/formatters、apps/desktop 两项目均 Done，无错误。
- `pnpm --filter @lazycat/desktop build:web`：`✓ built in 5.44s`（chunk >500kB 提示为既有警告）。
- `git diff --check`：干净（仅 tauri.ts 的 Windows CRLF checkout 提示，无空白错误、无行尾整文件改写）。

复查：

- `grep -rni widget apps/desktop/src apps/desktop/src-tauri/src apps/desktop/src-tauri/capabilities`：零命中。
- `ls apps/desktop/src-tauri/src/tools/`：widget 目录已消失，system_idle.rs 存在；system_idle 仅被 vault.rs（18、1649）、vault_lock.rs（3）与 mod.rs 声明引用。
- `user_settings` 无任何删除代码路径；`widget.*` 遗留键值按 Q2 保留。

与工单范围的偏差（均为移除的必要连带清理，已最小化）：

1. guards 平移时，原 `fullscreen_busy_app()` 的黑名单层（`check_foreground_blacklisted`）随删：其数据源是挂件 config 的 `fullscreen_blacklist`（widget 业务配置），挂件其余照删后该层无数据来源。`system_idle.rs` 模块注释已同步说明"两层判定"。Vault 只消费 `try_system_input_snapshot`/`SystemInputSnapshot`，不受影响。
2. `tools/system_idle.rs` 对 `pub use imp::is_locked;` 加 `#[allow(unused_imports)]` 并留注释：挂件删除后 bin 内暂无 is_locked 消费方，按"guards 内容基本原样、公开能力保留"平移，避免新增编译警告。
3. `tools/todo/mod.rs` 删除 `pub use helpers::is_open_status;`，`tools/todo/helpers.rs` 注释去掉 "`widget` 模块复用"：该再导出唯一存在理由是挂件 dashboard_logic 复用（HEAD 全仓唯一外部消费者），删除后成为死再导出并新增警告；注释引用已删除模块。todo 内部（items.rs）使用不受影响。
4. `tools/contract_tests.rs` 的 `SYNC_GUIDE` 文案删去 "、（写操作）mod.rs 挂件白名单"：白名单机制已随本单删除，保留会误导后续同步指引。
5. 工单未列出的 `composables/useNavigationHandoff.test.ts` 同样织入了 WIDGET_NAVIGATE 用例与 `onWidgetNavigate` handler，按"对应测试用例摘除、其余不动"处理（监听数断言 3→2）。
6. `App.vue` run closure（main.rs）参数 `app_handle` 改 `_app_handle`：on_app_exit 摘除后参数不再使用。
7. `components.d.ts` 由 build:web 自动再生，仅移除 4 个 Widget 组件声明（工单已知自动生成文件）。

工单范围外未动：README/AGENTS/process/docs（工单 03）、usage 工具、`.scratch/json-workbench-review/`、数据库数据；未执行 git commit，待主会话审查提交。
