# 02 移除收纳箱功能与采集链路

**What to build:** 彻底移除「收纳箱」（`inbox`）工具与剪贴板采集：面板、类型、12 条 IPC 通道、Rust 域、采集同意弹窗、设置节、抑制机制及其全部调用点。**保留**剪贴板后台序号广播与智能建议条（决策 Q5），把建议条依赖的「打开/定位路径」能力平移到中立位置。数据表与磁盘资产保留不动。完整背景见 `../spec.md`。

**Blocked by:** 01

**Status:** open

## 改动范围（探查基线，2026-11-28 快照，以实际代码为准）

前端删除：
- `apps/desktop/src/components/InboxPanel.vue`（2301 行）
- `apps/desktop/src/types/inbox.ts`

前端编辑：
- `composables/toolCatalog.ts`：「更多工具」组删 `inbox` 项（名称「收纳箱」）
- `tool-registry.ts`：删 `inbox` 注册
- `types/index.ts`：删 inbox 类型 re-export
- `bridge/tauri.ts`：删 12 条 `tool:inbox:*` 映射与 `suppressClipboardCapture` 包装
- `App.vue`：删剪贴板采集同意弹窗、`ensureInboxCaptureConsent` 及其 `onMounted` 调用
- `components/SettingsPanel.vue`：删「收纳箱」设置节（开关 / 隐藏时采集 / 保留天数 / 暂停 5 分钟）及对应加载与写回
- `components/ClipboardSuggestionBar.vue`：`open-path` 改调平移后的新通道，行为不变
- `components/ReferenceCard.vue`、`utils/vaultClipboard.ts`、`components/VaultPanel.vue`：删 `suppressClipboardCapture` 调用（采集不存在，抑制无对象）
- `types/navigation-handoff.ts`：`PendingInputSource` 删 `"inbox"`
- `utils/navigation-handoff.ts` 及其测试：删对应分支

Rust 删除：
- `apps/desktop/src-tauri/src/tools/inbox.rs`（1942 行，含 `ACTIONS` 白名单与保留策略常量）

Rust 编辑：
- `tools/mod.rs`：删 `pub mod inbox`、dispatch 分支、`supported_actions()` 条目
- `main.rs`：删 `suppress_clipboard_capture` command 注册
- `background.rs`：删该 Tauri command 与 `tools::inbox::process_clipboard_change` 调用；**保留** `EVENT_CLIPBOARD_CHANGED` 序号广播与线程本身
- `tools/image.rs`：删 `inbox::suppress_clipboard_image` 调用
- `tools/helpers.rs`：删 inbox schema 初始化（`inbox_items` / `inbox_file_refs` / `inbox_asset_refs` + 索引 + `inbox_fts` 虚表与 3 个触发器）
- `tools/system.rs`：接收从 `inbox` 平移来的 `open_path`（打开/在资源管理器中定位路径），作为 `system` 域的新 action
- `tools/contract_tests.rs`：删 `"inbox"` 域，补 `system` 域新通道对账

e2e：
- `apps/desktop/e2e/task-workspace.spec.ts`：删对 `inbox_capture_consent_ack` 的断言

不改：
- `inbox_*` 5 个设置键、`menu_visibility` / `favorites` / `tool_search_meta_v1` 中的 `inbox` 残留、`usage_daily` 中 `inbox` 计数
- 数据表结构与 `<data_dir>/inbox-assets/**` 磁盘内容

## 验收清单

- [ ] `grep -rni "inbox" apps/desktop/src apps/desktop/src-tauri/src apps/desktop/e2e` 零命中（注释、`dist*`、`.worktrees` 除外）
- [ ] `grep -rn "suppressClipboardCapture\|suppress_clipboard" apps/desktop` 零命中
- [ ] 剪贴板建议条仍可用：`EVENT_CLIPBOARD_CHANGED` 仍由 `background.rs` emit，`clipboard_detection` 设置仍生效，`ClipboardSuggestionBar` / `useClipboardSuggestion` 逻辑未被改动（「打开路径」动作改走 `tool:system:open-path`）
- [ ] 无任何 `DROP TABLE`、无删除 `inbox-assets` 目录、无清理 KV 的代码
- [ ] `cargo test`（在 `apps/desktop/src-tauri`）全绿
- [ ] `pnpm test`、`pnpm typecheck`、`pnpm --filter @lazycat/desktop build:web` 全绿
- [ ] `pnpm test:e2e`（或环境不具备时说明原因并以 `playwright test --list` 解析通过代替）
- [ ] `git diff --check` 干净

## Comments
