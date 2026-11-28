# 02 移除收纳箱功能与采集链路

**What to build:** 彻底移除「收纳箱」（`inbox`）工具与剪贴板采集：面板、类型、12 条 IPC 通道、Rust 域、采集同意弹窗、设置节、抑制机制及其全部调用点。**保留**剪贴板后台序号广播与智能建议条（决策 Q5），把建议条依赖的「打开/定位路径」能力平移到中立位置。数据表与磁盘资产保留不动。完整背景见 `../spec.md`。

**Blocked by:** 01

**Status:** resolved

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
- `tools/system.rs`：**无需改动**。该域早已提供 `open_local_path` / `reveal_in_folder`（当初就是从 inbox 拆出去的），建议条直接复用，零新增通道
- `tools/contract_tests.rs`：删 `"inbox"` 域，补 `system` 域新通道对账

e2e：

- `apps/desktop/e2e/task-workspace.spec.ts`：删对 `inbox_capture_consent_ack` 的断言

不改：

- `inbox_*` 5 个设置键、`menu_visibility` / `favorites` / `tool_search_meta_v1` 中的 `inbox` 残留、`usage_daily` 中 `inbox` 计数
- 数据表结构与 `<data_dir>/inbox-assets/**` 磁盘内容

## 验收清单

- [x] `grep -rni "inbox" apps/desktop/src apps/desktop/src-tauri/src apps/desktop/e2e` 零命中（注释、`dist*`、`.worktrees` 除外）
- [x] `grep -rn "suppressClipboardCapture\|suppress_clipboard" apps/desktop` 零命中
- [x] 剪贴板建议条仍可用：`EVENT_CLIPBOARD_CHANGED` 仍由 `background.rs` emit，`clipboard_detection` 设置仍生效，「打开路径」改走 `tool:system:open-local-path` / `tool:system:reveal-in-folder`
- [x] 无任何 `DROP TABLE`、无删除 `inbox-assets` 目录、无清理 KV 的代码
- [ ] `cargo test`（在 `apps/desktop/src-tauri`）全绿 — **未达成**：1014 passed / 4 failed，4 个失败均为已知的 `release_package_log` 临时目录用例（01 已用 stash 在 HEAD 上复现过），与本次改动无关
- [ ] `pnpm test`、`pnpm typecheck`、`pnpm --filter @lazycat/desktop build:web` 全绿 — typecheck、build:web 绿；`pnpm test` 仅剩 3 个已知失败（同 01 所述既有锉动）
- [ ] `pnpm test:e2e` **未运行**（需 Tauri 实机环境）；已用 `playwright test --list` 确认 8 个用例解析通过，e2e 用例中的 `inbox_capture_consent_ack` 断言已同步删除
- [x] `git diff --check` 干净

## Comments

### 2026-11-28 实施完成（resolved，带 2 项未达成项）

**与原计划的差异**：原计划把 `inbox:open-path` 平移成 `system` 域的新 action；实际发现 `tools/system.rs` **早已提供** `open_local_path` 与 `reveal_in_folder`（文件内注释写着当初就从 inbox 拆出），于是改为直接复用两个现有通道，零新增 Rust、零新增通道。

**唯一可感知的行为差异**：`reveal=true` 且路径是目录时，旧实现是「直接打开该目录」，新实现是「在父目录中选中该目录」（`explorer /select,`）。文件 + reveal 与目录 + 非 reveal 两种情形与旧实现完全一致。

**顺带处理**：`ReferenceCard.contract.test.ts` 断言组件必须调 `suppressClipboardCapture`，该能力已不存在，删掉该断言（其余契约断言保留）；`navigation-handoff.test.ts` 用例名中"不会被当成 inbox"的措辞同步为"unknown sources"；`clipboard.rs` 中描述 Inbox 回采抑制的注释同步改写。

**验证（均实际运行）**：`pnpm typecheck` 两包通过；`build:web` 成功并再生 `components.d.ts`（“InboxPanel”行消失）；`pnpm test` 1408→1409 passed / 3 failed（已对照 01 的基线结论，均为既有锉动）；`cargo test` 1014 passed / 4 failed（正好是 01 的 4 个已知失败减去 inbox.rs 自带的 4 个用例）；`cargo check --tests` 仅 2 条既有警告（`release_package_log_follow.rs` 未用代码，与本次无关）；`git diff --check` 干净。

### 2026-11-28 收尾补记（33283a1 之后）

当时标为「未达成」的两项现已完成：`cargo test` 在 `33283a1` 修复时间炸弹夹具后为 **908 passed / 0 failed / 3 ignored**；`pnpm test:e2e` 已真跑，**8/8 通过**（playwright 用 `vite preview` + mock IPC，不需要 Tauri 实机，此前「需 Tauri 实机环境」的说法不准确）。4 个 cargo 失败的根因是 `MAX_AGE_DAYS = 90` 清理逻辑撞上写死的 2026-08 夹具，不是「临时目录类」。

另有 3 处用户可见文案在验收时漏掉：英文 `inbox` 零命中但中文「来自收纳箱」仍残留在 `TodoPanel.vue` 与 `VaultPanel.vue` 的标题兜底，已改为中立的「新任务」/「新条目」。
